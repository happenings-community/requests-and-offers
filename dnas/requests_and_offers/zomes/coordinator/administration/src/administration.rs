use administration_integrity::*;
use hdk::prelude::*;
use utils::{
  errors::{AdministrationError, CommonError},
  grants::{grant_tag, Ability, Authority, Role},
  EntityActionHash, EntityActionHashAgents, EntityAgent, OriginalActionHash, PreviousActionHash,
};

use crate::external_calls::get_user_agents;
use crate::grants::{
  authority_for, can_local, holds_strict, holds_unrevoked, refuse_to_leave_no_administrator, require,
  revoke_all, write_grant,
};

/// Returns `true` if the calling agent is the network progenitor.
///
/// Checks the caller's own public key against the progenitor key stored in DNA properties.
/// Returns `false` when no progenitor key is configured (dev mode).
#[hdk_extern]
pub fn is_progenitor(_: ()) -> ExternResult<bool> {
  utils::check_if_progenitor()
}

/// Adds a new administrator for the entity specified in `input`.
///
/// Every administrator holds an `admin` grant. The caller's authority
/// for it is settled by [`authority_for`]: their own admin grant, or, for the first
/// administrators, the progenitor's signature over the grant, which is open to the
/// progenitor key and, where no key is configured, to any caller while no agent
/// holds a live admin grant (which the app reaches only through
/// `users_organizations::claim_first_administrator`, #600). Anyone else gets `Err(AdministrationError::Unauthorized)`
/// when there is a grant to write; when every key already holds one, nothing is written
/// and any caller gets `Ok(true)`.
///
/// Idempotent, key by key: a key that already holds a live admin grant is left as it is,
/// and one grant is written for each key that does not. The roster links carry the grants
/// in their tags, which is what their validators check.
#[hdk_extern]
pub fn add_administrator(input: EntityActionHashAgents) -> ExternResult<bool> {
  if input.agent_pubkeys.is_empty() {
    return Err(CommonError::InvalidData("an administrator needs an agent key".to_string()).into());
  }

  // Asked of the grants, key by key, not of the roster: after `revoke_role` the
  // roster still lists an entity whose keys hold nothing, and returning early on
  // its word would leave them with nothing.
  let path = Path::from(format!("{}.administrators", input.entity));
  let mut first_grant = None;
  for agent_pubkey in input.agent_pubkeys.clone() {
    // Whether a grant exists, counting now or not: a suspended administrator is not
    // given a second root grant.
    if holds_strict(&agent_pubkey, &Ability::Administer, &None)?.is_some() {
      continue;
    }
    // Only the first administrators are written here, on the progenitor's root.
    // Every later one accepts the role from an invitation (ruling 46), which
    // validation enforces.
    let authority = authority_for(Role::Admin, &None, &agent_pubkey)?;
    if !matches!(authority, Authority::Progenitor { .. }) {
      return Err(AdministrationError::AdminComesByInvitation.into());
    }
    let grant = write_grant(Role::Admin, agent_pubkey.clone(), None, authority)?;
    create_link(
      agent_pubkey,
      path.path_entry_hash()?,
      LinkTypes::AgentAdministrators,
      grant_tag(&grant),
    )?;
    first_grant.get_or_insert(grant);
  }

  // The roster entry for the listing, once, and only with a grant this call wrote:
  // its validator wants the link's author to have written the grant in its tag.
  let listed = check_if_entity_is_administrator(EntityActionHash {
    entity_original_action_hash: input.entity_original_action_hash.clone(),
    entity: input.entity.clone(),
  })?;
  if let (false, Some(roster_grant)) = (listed, first_grant.clone()) {
    create_link(
      path.path_entry_hash()?,
      input.entity_original_action_hash.clone(),
      LinkTypes::AllAdministrators,
      grant_tag(&roster_grant),
    )?;
  }

  // A grant counts only while its holder is accepted (ruling 59), and only an
  // accepted administrator can accept anyone, so the first administrator's own
  // profile is accepted here, on the grant just written. It adds no power: they are
  // the root of trust, and could accept themselves anyway.
  if let (true, Some(grant)) = (input.entity == "network", first_grant) {
    accept_own_profile(&input.entity_original_action_hash.0, grant)?;
  }

  Ok(true)
}

/// Accepts a profile on `authority`, unless it is accepted already.
fn accept_own_profile(user: &ActionHash, authority: ActionHash) -> ExternResult<()> {
  let entity = EntityActionHash { entity: "users".to_string(), entity_original_action_hash: OriginalActionHash(user.clone()) };
  let Some(current) = crate::status::get_latest_status_record_for_entity(entity)? else {
    return Ok(());
  };
  let status: Option<status::Status> = current.entry().to_app_option().ok().flatten();
  if status.is_some_and(|s| s.status_type == "accepted") {
    return Ok(());
  }
  crate::status::write_status(
    crate::status::UpdateEntityActionHash {
      entity: "users".to_string(),
      entity_original_action_hash: OriginalActionHash(user.clone()),
      status_original_action_hash: OriginalActionHash(current.action_address().clone()),
      status_previous_action_hash: PreviousActionHash(current.action_address().clone()),
      new_status: status::Status::accept(),
    },
    authority,
  )?;
  Ok(())
}

/// The administrators listed on the `"{entity}.administrators"` roster: one
/// `AllAdministrators` link for each person whose admin grant stands.
///
/// Each link's `target` is the original action hash of an administrator's profile.
/// The roster is an index and its links are never tombstoned (#234): removing an
/// administrator revokes their grant, and this read leaves out anyone whose every
/// key has no unrevoked admin grant. A suspended administrator stays listed, as
/// their grant stands; what they may do is `can`'s question.
#[hdk_extern]
pub fn get_all_administrators_links(entity: String) -> ExternResult<Vec<Link>> {
  let path = Path::from(format!("{}.administrators", entity));
  let link_type_filter = LinkTypes::AllAdministrators
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let mut listed: Vec<Link> = Vec::new();
  for link in get_links(
    LinkQuery::new(path.path_entry_hash()?, link_type_filter),
    GetStrategy::Network,
  )? {
    if listed.iter().any(|kept| kept.target == link.target) {
      continue;
    }
    if names_an_administrator(&link)? {
      listed.push(link);
    }
  }
  Ok(listed)
}

/// Whether a roster link's person holds an unrevoked admin grant on any of their keys.
fn names_an_administrator(link: &Link) -> ExternResult<bool> {
  let Some(user) = link.target.clone().into_action_hash() else {
    return Ok(false);
  };
  for agent in get_user_agents(user)? {
    if holds_unrevoked(&agent, &Ability::Administer, &None)?.is_some() {
      return Ok(true);
    }
  }
  Ok(false)
}

/// Returns `true` if the entity identified by `input.entity_original_action_hash` appears in the `AllAdministrators` link index for `input.entity`.
#[hdk_extern]
pub fn check_if_entity_is_administrator(input: EntityActionHash) -> ExternResult<bool> {
  let links = get_all_administrators_links(input.entity)?;
  if links
    .iter()
    .any(|link| link.target == input.entity_original_action_hash.clone().into())
  {
    return Ok(true);
  }
  Ok(false)
}

/// Whether an agent administers the network now.
///
/// Answered from the chain of grants, by the same `can` every role-gated
/// write asks, and not from the `AgentAdministrators` roster link. The roster
/// is an index for listing administrators; read as a permission it was a
/// second source of truth, and a weaker one: a roster link is valid whenever
/// its tag carries an admin grant written by the link's author, which a
/// removed administrator's forged grant satisfies. One question, one reader.
///
/// `input.entity` is not read: `"network"` is the only entity administrators
/// have, and an admin grant has no narrower scope.
#[hdk_extern]
pub fn check_if_agent_is_administrator(input: EntityAgent) -> ExternResult<bool> {
  Ok(can_local(&input.agent_pubkey, &Ability::Administer, &None)?.is_some())
}

/// Removes an administrator from the entity specified in `input`.
///
/// The caller needs an admin grant. Returns `Err(AdministrationError::Unauthorized)`
/// otherwise. Returns `Err(AdministrationError::LastAdmin)` if removing this administrator
/// would leave the entity with no administrators (preventing lock-out).
///
/// Revokes each agent's admin grant, which is what ends the role. The roster
/// links stay, as every roster link does (#234): the roster lists only people
/// whose grant stands, so the revocation takes this person off it. The grants
/// stand as records; what they authorised stands.
#[hdk_extern]
pub fn remove_administrator(input: EntityActionHashAgents) -> ExternResult<bool> {
  require(Ability::Grant(Role::Admin), None)?;

  if input.agent_pubkeys.is_empty() {
    return Err(CommonError::InvalidData("an administrator needs an agent key".to_string()).into());
  }
  // Counted from the live grants, not the roster: see `live_administrators`.
  refuse_to_leave_no_administrator(&input.agent_pubkeys)?;

  // The grants first: they are the role. The caller's own key last, so an
  // administrator stepping down with several keys still holds the authority
  // to revoke each of the others.
  let me = agent_info()?.agent_initial_pubkey;
  let mut leaving = input.agent_pubkeys.clone();
  leaving.sort_by_key(|agent_pubkey| agent_pubkey == &me);
  for agent_pubkey in &leaving {
    revoke_all(agent_pubkey, Role::Admin, &None, "removed as administrator")?;
  }

  // The roster links stay: the revoked grants take this person off the roster.
  Ok(true)
}
