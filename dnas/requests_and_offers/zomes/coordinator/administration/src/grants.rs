//! The chain of grants, written and read: the first administrators' grants,
//! `revoke_role` and `can`, which every other coordinator reaches through
//! `external_calls`. Every later grant is accepted from an invitation
//! (`invitations.rs`).
//!
//! The entries and their validation are in `administration_integrity` and
//! `utils::grants`. This file is the app's side: it decides what authority a
//! new grant rests on, writes the grant with its index links, and answers
//! "does this agent hold a grant that covers this act?" with the grant's hash,
//! which the caller attaches to the write it is about to make.
//!
//! `can` lives here, in the administration zome, because the grants and their
//! index links are this zome's types and one reader keeps one source of truth.

use administration_integrity::*;
use hdk::prelude::*;
use utils::{
  errors::{AdministrationError, CommonError},
  grants::{
    grant_covers, grant_tag, Ability, Authority, CanInput, GrantBody,
    RevokeRolesOfInput, Role, RoleGrant, RoleRevocation,
  },
  DnaProperties,
};

fn my_pubkey() -> ExternResult<AgentPubKey> {
  Ok(agent_info()?.agent_initial_pubkey)
}

fn links_from(base: impl Into<AnyLinkableHash>, link_type: LinkTypes) -> ExternResult<Vec<Link>> {
  let filter = link_type
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  get_links(LinkQuery::new(base.into(), filter), GetStrategy::Network)
}

/// A grant's record, or `None` when no peer this conductor reached gave it.
///
/// `None` is not proof the grant is invalid. An `AgentGrants` or `AllGrants`
/// link only validates once its grant does (`validate_grant_index_link` loads
/// it with `must_get_valid_record`), so a grant reached through one is valid;
/// `None` means its record's authorities did not answer this conductor.
fn fetch_grant(hash: &ActionHash) -> ExternResult<Option<RoleGrant>> {
  let Some(record) = get(hash.clone(), GetOptions::default())? else {
    return Ok(None);
  };
  let grant = record
    .entry()
    .to_app_option::<RoleGrant>()
    .map_err(|_| CommonError::InvalidData("grant".to_string()))?
    .ok_or_else(|| CommonError::EntryNotFound("grant".to_string()))?;
  Ok(Some(grant))
}

fn grant_at(hash: &ActionHash) -> ExternResult<RoleGrant> {
  fetch_grant(hash)?.ok_or_else(|| CommonError::RecordNotFound("grant".to_string()).into())
}

fn is_revoked(grant: &ActionHash) -> ExternResult<bool> {
  Ok(!links_from(grant.clone(), LinkTypes::GrantRevocations)?.is_empty())
}

/// [`is_revoked`], for the invitations module.
pub(crate) fn revoked(grant: &ActionHash) -> ExternResult<bool> {
  is_revoked(grant)
}

/// What a reader of an agent's grants does with one it is pointed at and
/// cannot fetch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Missing {
  /// Stop with `RecordNotFound`. For the callers that revoke, count or decide
  /// whether to write a grant: leaving one out there would revoke too little
  /// (a suspension that leaves a member grant standing) or decide on half the
  /// facts.
  Refuse,
  /// Leave it out. For the permission question: a grant nobody will give
  /// confers nothing, so the agent is judged on the grants that can be read,
  /// rather than every check they make failing because one record is out of
  /// reach.
  Skip,
}

/// The walk both readers share, kept free of host calls so it can be tested
/// as it stands: revoked grants are passed over before they are fetched, and
/// `missing` decides what an unfetchable one does.
fn walk_grants<E>(
  targets: impl IntoIterator<Item = ActionHash>,
  missing: Missing,
  mut is_revoked: impl FnMut(&ActionHash) -> Result<bool, E>,
  mut fetch: impl FnMut(&ActionHash) -> Result<Option<RoleGrant>, E>,
  not_found: impl Fn() -> E,
) -> Result<Vec<(ActionHash, RoleGrant)>, E> {
  let mut grants = Vec::new();
  for hash in targets {
    if is_revoked(&hash)? {
      continue;
    }
    match fetch(&hash)? {
      Some(grant) => grants.push((hash, grant)),
      None if missing == Missing::Skip => continue,
      None => return Err(not_found()),
    }
  }
  Ok(grants)
}

fn grants_of(agent: &AgentPubKey, missing: Missing) -> ExternResult<Vec<(ActionHash, RoleGrant)>> {
  let mut links = links_from(agent.clone(), LinkTypes::AgentGrants)?;
  links.sort_by_key(|link| link.timestamp);
  let walked = walk_grants(
    links
      .into_iter()
      .filter_map(|link| link.target.into_action_hash()),
    missing,
    is_revoked,
    fetch_grant,
    || CommonError::RecordNotFound("grant".to_string()).into(),
  )?;
  // A grant accepted from an invitation counts only if the invitation was still
  // open when it was written (ruling 46): validation sees neither a withdrawal nor
  // a revocation of the inviter's grant.
  let mut live = Vec::with_capacity(walked.len());
  for (hash, grant) in walked {
    if crate::invitations::accepted_in_time(&hash, &grant)? {
      live.push((hash, grant));
    }
  }
  Ok(live)
}

/// Every grant an agent holds that has not been revoked, newest last.
///
/// Read-side, and the whole of the read side: validation can prove a grant
/// exists and cannot prove that no revocation names it, so the reader leaves
/// out a revoked grant. It does not ask whether the grant *beneath* this one
/// has since been revoked. What a holder gave while they held a role stands
/// when they lose it; a grant written after that, by a modified client, is
/// valid and is returned. That limit is stated in the spec.
///
/// Fails with `RecordNotFound` if any unrevoked grant can't be fetched: this
/// is the reader for revoking and for deciding whether to write a grant
/// (also through [`can_local_strict`]). The permission question uses
/// [`held_grants_of`].
pub fn live_grants_of(agent: &AgentPubKey) -> ExternResult<Vec<(ActionHash, RoleGrant)>> {
  grants_of(agent, Missing::Refuse)
}

/// As [`live_grants_of`], leaving out any grant whose record can't be fetched.
///
/// For the permission question only ([`can_local`] and `get_agent_grants`).
/// Without it, one grant record out of this conductor's reach made every check
/// the agent made fail with `RecordNotFound("grant")`, and the interface read
/// that as having no profile (tester build, 4 December).
pub fn held_grants_of(agent: &AgentPubKey) -> ExternResult<Vec<(ActionHash, RoleGrant)>> {
  grants_of(agent, Missing::Skip)
}

/// Whether the agent has ever been given this role in this scope, by a grant
/// that is live or one since revoked.
pub fn was_ever_granted(
  agent: &AgentPubKey,
  role: Role,
  scope: &Option<ActionHash>,
) -> ExternResult<bool> {
  for link in links_from(agent.clone(), LinkTypes::AgentGrants)? {
    let Some(hash) = link.target.into_action_hash() else {
      continue;
    };
    let grant = grant_at(&hash)?;
    if grant.parsed_role() == Ok(role) && &grant.scope == scope {
      return Ok(true);
    }
  }
  Ok(false)
}

/// The agents who hold a live network administrator grant, read from the
/// grants themselves through the `AllGrants` index.
///
/// The roster links cannot answer this. `revoke_role` ends a role without
/// touching them, so a count of roster links can say two where one
/// administrator is left (found on the home server run of 12 November). A grant
/// counts only if it is unrevoked and consented to, as `can` asks.
pub fn live_administrators() -> ExternResult<HashSet<AgentPubKey>> {
  let mut holders = HashSet::new();
  for link in links_from(
    Path::from(format!("grants.{}", Role::Admin)).path_entry_hash()?,
    LinkTypes::AllGrants,
  )? {
    let Some(hash) = link.target.into_action_hash() else {
      continue;
    };
    let grant = grant_at(&hash)?;
    if grant.parsed_role() != Ok(Role::Admin) || grant.scope.is_some() || holders.contains(&grant.holder) {
      continue;
    }
    // Consent too, as `can` asks: a grant accepted from a withdrawn invitation is
    // valid but confers nothing, so it must not count here either, where
    // messaging addresses administrators' mail and the last-administrator guard
    // counts them.
    if !is_revoked(&hash)? && crate::invitations::accepted_in_time(&hash, &grant)? {
      holders.insert(grant.holder);
    }
  }
  Ok(holders)
}

/// The agents who hold a live network administrator grant, sorted, for another zome.
///
/// Messaging reads this to address a message to the administrators. The roster
/// links cannot answer it: `revoke_role` leaves a revoked administrator on them,
/// and a tombstone on one needs no grant, so any member can empty the roster.
///
/// It gives the answer `holds_role` gives, through a different index: `holds_role`
/// reads the holder's `AgentGrants`, this reads `AllGrants`. They agree because
/// [`write_grant`] writes both links for every grant and neither can be tombstoned;
/// a granter with a modified client could write only one, and then the two disagree
/// about the grant that granter wrote. A third index would have to keep the same pair.
/// They also differ while a grant record is out of this node's reach: `holds_role`,
/// through the lenient `can`, answers that the agent does not hold the role, and
/// this errors.
#[hdk_extern]
pub fn get_live_administrator_agents(_: ()) -> ExternResult<Vec<AgentPubKey>> {
  let mut agents: Vec<AgentPubKey> = live_administrators()?.into_iter().collect();
  agents.sort();
  Ok(agents)
}

/// Whether any agent holds a live network administrator grant.
/// `can_claim_first_administrator` and `claim_first_administrator` ask this
/// before offering the first user the root on a network with no progenitor key,
/// so it and [`authority_for`] cannot disagree.
#[hdk_extern]
pub fn is_there_an_administrator(_: ()) -> ExternResult<bool> {
  Ok(!live_administrators()?.is_empty())
}

/// Refuses an act that would leave the network with no administrator.
///
/// The one place the rule lives: `remove_administrator` asks it for everyone
/// it is about to remove, and `revoke_role` for the holder of an admin grant
/// it is about to withdraw, so the public extern cannot go round it.
pub fn refuse_to_leave_no_administrator(leaving: &[AgentPubKey]) -> ExternResult<()> {
  let live = live_administrators()?;
  if live.iter().all(|holder| leaving.contains(holder)) {
    return Err(AdministrationError::LastAdmin.into());
  }
  Ok(())
}

/// The first of these grants that covers an ability in a scope.
fn covering(
  grants: Vec<(ActionHash, RoleGrant)>,
  ability: &Ability,
  scope: &Option<ActionHash>,
) -> Option<ActionHash> {
  grants.into_iter().find_map(|(hash, grant)| {
    let role = grant.parsed_role().ok()?;
    grant_covers(role, &grant.scope, ability, scope).then_some(hash)
  })
}

/// The agent's grant that covers an ability in a scope, or none. The app's one
/// permission question: every coordinator check asks this and attaches the
/// answer to its write. Reads [`held_grants_of`], so a grant whose record
/// can't be fetched counts as not held.
pub fn can_local(
  agent: &AgentPubKey,
  ability: &Ability,
  scope: &Option<ActionHash>,
) -> ExternResult<Option<ActionHash>> {
  Ok(covering(held_grants_of(agent)?, ability, scope))
}

/// As [`can_local`], failing with `RecordNotFound` if any unrevoked grant
/// can't be fetched. For the two granting decisions: the authority a new grant
/// rests on ([`authority_for`]), and whether `add_administrator` should write
/// an admin grant at all. Read leniently, an unreadable admin grant would there
/// mean a second grant written, or on a network with no progenitor key the
/// bootstrap root offered to an administrator who already holds one.
pub fn can_local_strict(
  agent: &AgentPubKey,
  ability: &Ability,
  scope: &Option<ActionHash>,
) -> ExternResult<Option<ActionHash>> {
  Ok(covering(live_grants_of(agent)?, ability, scope))
}

/// The agent's grant that covers an ability in a scope, or none.
#[hdk_extern]
pub fn can(input: CanInput) -> ExternResult<Option<ActionHash>> {
  can_local(&input.agent, &input.ability, &input.scope)
}

/// The calling agent's grant for an ability, or `Unauthorized`.
pub fn require(ability: Ability, scope: Option<ActionHash>) -> ExternResult<ActionHash> {
  can_local(&my_pubkey()?, &ability, &scope)?.ok_or_else(|| AdministrationError::Unauthorized.into())
}

/// What a new grant by the caller rests on: the caller's own grant that may
/// give this role, or, for the first administrators, the progenitor's signature
/// over the grant's body. The root is open to the progenitor key, and, where
/// no key is configured, to any caller while no agent holds a live admin grant:
/// the bootstrap `add_administrator` has always had, which the app reaches only
/// through `claim_first_administrator` since #600.
pub fn authority_for(role: Role, scope: &Option<ActionHash>, holder: &AgentPubKey) -> ExternResult<Authority> {
  let me = my_pubkey()?;
  if let Some(grant) = can_local_strict(&me, &Ability::Grant(role), scope)? {
    return Ok(Authority::Grant(grant));
  }
  if role == Role::Admin {
    let progenitor_configured = DnaProperties::get_progenitor_pubkey()?.is_some();
    let bootstrap = !progenitor_configured && live_administrators()?.is_empty();
    if utils::check_if_progenitor()? || bootstrap {
      let body = GrantBody {
        role: role.to_string(),
        holder: holder.clone(),
        scope: scope.clone(),
      };
      let signature = sign(me, &body)?;
      return Ok(Authority::Progenitor { signature });
    }
  }
  Err(AdministrationError::Unauthorized.into())
}

/// Writes a grant and its two index links. The caller has settled the
/// authority with [`authority_for`] or holds one already.
pub fn write_grant(
  role: Role,
  holder: AgentPubKey,
  scope: Option<ActionHash>,
  authority: Authority,
) -> ExternResult<ActionHash> {
  let grant = RoleGrant {
    role: role.to_string(),
    holder: holder.clone(),
    scope,
    authority,
  };
  let hash = create_entry(&EntryTypes::RoleGrant(grant))?;
  create_link(holder, hash.clone(), LinkTypes::AgentGrants, grant_tag(&hash))?;
  create_link(
    Path::from(format!("grants.{}", role)).path_entry_hash()?,
    hash.clone(),
    LinkTypes::AllGrants,
    grant_tag(&hash),
  )?;
  Ok(hash)
}

/// Input for `revoke_role`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct RevokeRoleInput {
  pub grant: ActionHash,
  pub reason: String,
}

/// Withdraws a grant. The caller needs a grant that could have given the role
/// (`may_grant`); the revocation names it. The grant stands as a record and
/// `can` stops returning it.
#[hdk_extern]
pub fn revoke_role(input: RevokeRoleInput) -> ExternResult<ActionHash> {
  if is_revoked(&input.grant)? {
    return Err(CommonError::InvalidData("that grant is already revoked".to_string()).into());
  }
  let grant = grant_at(&input.grant)?;
  let role = grant
    .parsed_role()
    .map_err(|reason| CommonError::InvalidData(reason.to_string()))?;
  let authority = require(Ability::Grant(role), grant.scope.clone())?;
  if role == Role::Admin && grant.scope.is_none() {
    // Only when this is the holder's last live admin grant does the holder leave.
    let holds_another = live_grants_of(&grant.holder)?.into_iter().any(|(hash, other)| {
      hash != input.grant && other.parsed_role() == Ok(Role::Admin) && other.scope.is_none()
    });
    if !holds_another {
      refuse_to_leave_no_administrator(std::slice::from_ref(&grant.holder))?;
    }
  }
  let hash = create_entry(&EntryTypes::RoleRevocation(RoleRevocation {
    grant: input.grant.clone(),
    authority,
    reason: input.reason,
  }))?;
  create_link(input.grant, hash.clone(), LinkTypes::GrantRevocations, ())?;
  Ok(hash)
}

/// Withdraws every live grant of one role an agent holds in a scope. Returns
/// how many were revoked.
pub fn revoke_all(
  holder: &AgentPubKey,
  role: Role,
  scope: &Option<ActionHash>,
  reason: &str,
) -> ExternResult<usize> {
  let mut revoked = 0;
  for (hash, grant) in live_grants_of(holder)? {
    if grant.parsed_role() == Ok(role) && &grant.scope == scope {
      revoke_role(RevokeRoleInput {
        grant: hash,
        reason: reason.to_string(),
      })?;
      revoked += 1;
    }
  }
  Ok(revoked)
}

/// Withdraws every live grant of one role an agent holds in a scope, for another
/// zome: an organisation removing a coordinator. Returns how many were revoked.
#[hdk_extern]
pub fn revoke_roles_of(input: RevokeRolesOfInput) -> ExternResult<usize> {
  revoke_all(&input.holder, input.role, &input.scope, &input.reason)
}

/// Every live grant an agent holds, as records. A grant whose record can't be
/// fetched is left out, as [`held_grants_of`] does.
#[hdk_extern]
pub fn get_agent_grants(agent: AgentPubKey) -> ExternResult<Vec<Record>> {
  let mut records = Vec::new();
  for (hash, _) in held_grants_of(&agent)? {
    if let Some(record) = get(hash, GetOptions::default())? {
      records.push(record);
    }
  }
  Ok(records)
}

/// Every grant of a role ever written, revoked ones included, for the record.
#[hdk_extern]
pub fn get_all_grants_for_role(role: Role) -> ExternResult<Vec<Record>> {
  links_from(
    Path::from(format!("grants.{}", role)).path_entry_hash()?,
    LinkTypes::AllGrants,
  )?
  .into_iter()
  .filter_map(|link| link.target.into_action_hash())
  .map(|hash| {
    get(hash, GetOptions::default())?
      .ok_or_else(|| CommonError::RecordNotFound("grant".to_string()).into())
  })
  .collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::cell::RefCell;

  fn hash(byte: u8) -> ActionHash {
    ActionHash::from_raw_36(vec![byte; 36])
  }

  fn member_grant(holder: u8) -> RoleGrant {
    RoleGrant {
      role: Role::Member.to_string(),
      holder: AgentPubKey::from_raw_36(vec![holder; 36]),
      scope: None,
      authority: Authority::Grant(hash(200)),
    }
  }

  /// Grant 1 is fetchable, grant 2 is out of reach, grant 3 is fetchable.
  fn fetch(hash: &ActionHash) -> Result<Option<RoleGrant>, String> {
    match hash.get_raw_36()[0] {
      2 => Ok(None),
      n => Ok(Some(member_grant(n))),
    }
  }

  fn never_revoked(_: &ActionHash) -> Result<bool, String> {
    Ok(false)
  }

  fn not_found() -> String {
    "grant".to_string()
  }

  /// The permission reader judges the agent on the grants it can read.
  ///
  /// This is the case found in the tester build on 4 December: a member's
  /// `AgentGrants` link was readable and the grant it names was not, and every
  /// check they made failed with `RecordNotFound("grant")`. A Sweettest can't
  /// produce it, because Sweettest waits for consistency and every conductor
  /// then holds every record; the walk is pure so the rule can be proven here.
  ///
  /// **To make this go red:** in `walk_grants`, delete the
  /// `None if missing == Missing::Skip => continue,` arm, which is how alpha 2
  /// read every grant. The walk then fails on grant 2.
  #[test]
  fn the_permission_reader_leaves_out_a_grant_it_cannot_fetch() {
    let held = walk_grants(
      [hash(1), hash(2), hash(3)],
      Missing::Skip,
      never_revoked,
      fetch,
      not_found,
    )
    .expect("one unfetchable grant must not fail the whole read");
    let hashes: Vec<ActionHash> = held.into_iter().map(|(h, _)| h).collect();
    assert_eq!(hashes, vec![hash(1), hash(3)]);
  }

  /// Revoking and deciding whether to write a grant still refuse to go on with
  /// a grant they can't read, so a suspension can't leave one standing unseen.
  #[test]
  fn the_bookkeeping_reader_refuses_a_grant_it_cannot_fetch() {
    let result = walk_grants(
      [hash(1), hash(2), hash(3)],
      Missing::Refuse,
      never_revoked,
      fetch,
      not_found,
    );
    assert_eq!(result.err(), Some("grant".to_string()));
  }

  /// A revoked grant is passed over before it is fetched, by both readers, so
  /// a revoked grant out of reach blocks nothing.
  #[test]
  fn a_revoked_grant_is_never_fetched() {
    for missing in [Missing::Skip, Missing::Refuse] {
      let fetched = RefCell::new(Vec::new());
      let held = walk_grants(
        [hash(1), hash(2), hash(3)],
        missing,
        |h: &ActionHash| Ok::<bool, String>(h == &hash(2)),
        |h: &ActionHash| {
          fetched.borrow_mut().push(h.clone());
          fetch(h)
        },
        not_found,
      )
      .expect("the only unfetchable grant is revoked");
      assert_eq!(held.len(), 2);
      assert!(
        !fetched.borrow().contains(&hash(2)),
        "{missing:?} fetched a revoked grant"
      );
    }
  }
}
