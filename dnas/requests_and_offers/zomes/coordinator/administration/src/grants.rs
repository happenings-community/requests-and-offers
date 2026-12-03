//! The chain of grants, written and read: `grant_role`, `revoke_role` and
//! `can`, which every other coordinator reaches through `external_calls`.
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
    accepted_from_tag, admin_list_tag, first_lists_base, founders_signed_list, founding_for,
    grant_covers, grant_tag, list_role, parse_admin_list_tag, OrganizationAcceptance,
    OrganizationEditInput, Ability, AdminList, AdminListTag, Authority, CanInput, CutOff,
    GrantBody, GrantRoleInput, RevokeRolesOfInput, Role, RoleGrant, RoleRevocation,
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

fn grant_at(hash: &ActionHash) -> ExternResult<RoleGrant> {
  let record = get(hash.clone(), GetOptions::default())?
    .ok_or_else(|| CommonError::RecordNotFound("grant".to_string()))?;
  record
    .entry()
    .to_app_option::<RoleGrant>()
    .map_err(|_| CommonError::InvalidData("grant".to_string()))?
    .ok_or_else(|| CommonError::EntryNotFound("grant".to_string()).into())
}

fn is_revoked(grant: &ActionHash) -> ExternResult<bool> {
  let links = links_from(grant.clone(), LinkTypes::GrantRevocations)?;
  if links.is_empty() {
    return Ok(false);
  }
  if DnaProperties::get_founding_quorum()?.is_none() {
    return Ok(true);
  }
  // On a founded network (spike for #616) a revocation counts only while the authority it
  // was written on stands, as a grant made on that authority would: an administrator or a
  // coordinator a list has dropped cannot take away others' grants after her cut-off.
  let mut lines = Lines::default();
  for link in links {
    let Some(revocation) = link.target.into_action_hash() else {
      continue;
    };
    if revocation_stands(&mut lines, &revocation)? {
      return Ok(true);
    }
  }
  Ok(false)
}

/// Whether a revocation stands on the authority it names. The grant it was written on
/// must stand, as `can_local` asks of any grant; and if that grant is a seat (an
/// administrator's, or a coordinator's in an organisation with lists), the revocation is
/// an act of that seat, which must stand on its scope's line (`act_stands_in`).
///
/// While the network's lists, or those of the seat's scope, are contested or past the
/// read bound, every revocation counts, as on an unfounded network: failing closed here
/// means a revoked grant stays revoked, so a suspended member or a removed coordinator
/// does not come back during a dispute.
///
/// Not checked: whether the grant it was written on has itself been revoked. A revoked
/// coordinator's revocations still count, as before the spike: checking would recurse,
/// and two holders revoking each other would cycle.
fn revocation_stands(lines: &mut Lines, revocation: &ActionHash) -> ExternResult<bool> {
  if lines.loaded(&None)?.unsettled() {
    return Ok(true);
  }
  let Some(record) = get(revocation.clone(), GetOptions::default())? else {
    return Ok(false);
  };
  let Ok(Some(entry)) = record.entry().to_app_option::<RoleRevocation>() else {
    return Ok(false);
  };
  let Ok(authority) = grant_at(&entry.authority) else {
    return Ok(false);
  };
  let seat_scope = lines.seat_scope(&authority)?;
  if let Some(scope) = &seat_scope {
    if lines.loaded(scope)?.unsettled() {
      return Ok(true);
    }
  }
  if !stands_on_its_authority(lines, &entry.authority, &authority)? {
    return Ok(false);
  }
  if let Some(scope) = seat_scope {
    let line = lines.loaded(&scope)?;
    return Ok(cites_the_line(line, &authority)? && act_stands_in(line, revocation)?);
  }
  Ok(true)
}

/// The lines of lists read so far, one per scope, and which scopes have lists (spike for
/// #616). Read once per check, and only when a check needs them.
#[derive(Default)]
struct Lines {
  followed: std::collections::HashMap<Option<ActionHash>, Followed>,
  with_lists: std::collections::HashMap<Option<ActionHash>, bool>,
}

impl Lines {
  /// The line this scope follows.
  fn loaded(&mut self, scope: &Option<ActionHash>) -> ExternResult<&Followed> {
    if !self.followed.contains_key(scope) {
      let line = followed(scope)?;
      self.followed.insert(scope.clone(), line);
    }
    self
      .followed
      .get(scope)
      .ok_or_else(|| CommonError::InvalidData("the admin lists".to_string()).into())
  }

  /// Whether this scope's seats come from lists: a founded network, or an organisation
  /// whose claim carries founding keys on one. An organisation whose claim cannot be
  /// read has none.
  fn has_lists(&mut self, scope: &Option<ActionHash>) -> ExternResult<bool> {
    if let Some(known) = self.with_lists.get(scope) {
      return Ok(*known);
    }
    let has = matches!(founding_for(scope)?, Ok(Some(_)));
    self.with_lists.insert(scope.clone(), has);
    Ok(has)
  }

  /// The scope whose lists seat this grant's holder, if the grant is a seat there: an
  /// admin grant on a founded network, or a coordinator grant in an organisation with
  /// lists. `None` for any other grant.
  fn seat_scope(&mut self, grant: &RoleGrant) -> ExternResult<Option<Option<ActionHash>>> {
    let Ok(role) = grant.parsed_role() else {
      return Ok(None);
    };
    if role != list_role(&grant.scope) || !matches!(role, Role::Admin | Role::OrgCoordinator) {
      return Ok(None);
    }
    Ok(self.has_lists(&grant.scope)?.then(|| grant.scope.clone()))
  }
}

/// Every grant an agent holds that has not been revoked, newest last.
///
/// Read-side, and the whole of the read side: validation can prove a grant
/// exists and cannot prove that no revocation names it, so the reader leaves
/// out a revoked grant. It does not ask whether the grant *beneath* this one
/// has since been revoked. What a holder gave while they held a role stands
/// when they lose it; a grant written after that, by a modified client, is
/// valid and is returned. That limit is stated in the spec.
pub fn live_grants_of(agent: &AgentPubKey) -> ExternResult<Vec<(ActionHash, RoleGrant)>> {
  let mut links = links_from(agent.clone(), LinkTypes::AgentGrants)?;
  links.sort_by_key(|link| link.timestamp);
  let mut grants = Vec::new();
  for link in links {
    let Some(hash) = link.target.into_action_hash() else {
      continue;
    };
    if is_revoked(&hash)? {
      continue;
    }
    grants.push((hash.clone(), grant_at(&hash)?));
  }
  Ok(grants)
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
/// touching them and `grant_role` gives one without writing them, so a count
/// of roster links can say two where one administrator is left, or none where
/// there is one (found on the home server run of 12 November).
pub fn live_administrators() -> ExternResult<HashSet<AgentPubKey>> {
  let mut holders = HashSet::new();
  let mut standing_candidates: Vec<(ActionHash, RoleGrant)> = Vec::new();
  for link in links_from(
    Path::from(format!("grants.{}", Role::Admin)).path_entry_hash()?,
    LinkTypes::AllGrants,
  )? {
    let Some(hash) = link.target.into_action_hash() else {
      continue;
    };
    let grant = grant_at(&hash)?;
    if grant.parsed_role() != Ok(Role::Admin) || grant.scope.is_some() {
      continue;
    }
    if !is_revoked(&hash)? {
      standing_candidates.push((hash, grant.clone()));
      holders.insert(grant.holder);
    }
  }
  // On a founded network (spike for #616), the same two checks `can_local` makes: the
  // holder holds a seat, and their grant stands on what authorised it.
  if DnaProperties::get_founding_quorum()?.is_some() {
    let mut lines = Lines::default();
    let mut seat: std::collections::HashMap<AgentPubKey, bool> = Default::default();
    let mut seated = HashSet::new();
    for (hash, grant) in standing_candidates {
      if seated.contains(&grant.holder) {
        continue;
      }
      let allowed = match seat.get(&grant.holder) {
        Some(allowed) => *allowed,
        None => {
          let allowed = seat_allowed_in(lines.loaded(&None)?, &grant.holder)?;
          seat.insert(grant.holder.clone(), allowed);
          allowed
        }
      };
      if allowed
        && cites_the_line(lines.loaded(&None)?, &grant)?
        && stands_on_its_authority(&mut lines, &hash, &grant)?
      {
        seated.insert(grant.holder);
      }
    }
    return Ok(seated);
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
#[hdk_extern]
pub fn get_live_administrator_agents(_: ()) -> ExternResult<Vec<AgentPubKey>> {
  let mut agents: Vec<AgentPubKey> = live_administrators()?.into_iter().collect();
  agents.sort();
  Ok(agents)
}

/// Whether any agent holds a live network administrator grant. `create_user`
/// asks this before offering the first user the root on a network with no
/// progenitor key, so it and [`authority_for`] cannot disagree.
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

/// The agent's grant that covers an ability in a scope, or none. The app's one
/// permission question: every coordinator check asks this and attaches the
/// answer to its write.
pub fn can_local(
  agent: &AgentPubKey,
  ability: &Ability,
  scope: &Option<ActionHash>,
) -> ExternResult<Option<ActionHash>> {
  // On a founded network (spike for #616) a seat counts only while its holder holds it on
  // its scope's line (`seat_counts`): an administrator's on the network's lists, a
  // coordinator's on their organisation's. And a grant counts only while what it rests on
  // stands (`stands_on_its_authority`). The lists are read only when a check needs them.
  if DnaProperties::get_founding_quorum()?.is_none() {
    return Ok(
      live_grants_of(agent)?
        .into_iter()
        .find(|(_, grant)| {
          grant
            .parsed_role()
            .map(|role| grant_covers(role, &grant.scope, ability, scope))
            .unwrap_or(false)
        })
        .map(|(hash, _)| hash),
    );
  }
  let mut lines = Lines::default();
  for (hash, grant) in live_grants_of(agent)? {
    let Ok(role) = grant.parsed_role() else {
      continue;
    };
    if !grant_covers(role, &grant.scope, ability, scope) {
      continue;
    }
    if let Some(seat_scope) = lines.seat_scope(&grant)? {
      if !seat_counts(&mut lines, &seat_scope, agent, &grant)? {
        continue;
      }
    }
    if !stands_on_its_authority(&mut lines, &hash, &grant)? {
      continue;
    }
    return Ok(Some(hash));
  }
  Ok(None)
}

/// Whether a seat counts now (spike for #616): its holder may hold a seat on the scope's
/// line (`seat_allowed_in`), the seat cites a list on that line (`cites_the_line`), and,
/// for an organisation, the organisation is accepted.
fn seat_counts(
  lines: &mut Lines,
  scope: &Option<ActionHash>,
  agent: &AgentPubKey,
  grant: &RoleGrant,
) -> ExternResult<bool> {
  if let Some(organization) = scope {
    if !organization_accepted(lines, organization)? {
      return Ok(false);
    }
  }
  let line = lines.loaded(scope)?;
  Ok(seat_allowed_in(line, agent)? && cites_the_line(line, grant)?)
}

/// Whether an organisation is accepted (spike for #616). Its lists seat nobody before: a
/// claimant can sign their own list 0 and take a seat, which counts only once
/// administrators have accepted the claim (Sam, 2 December).
///
/// Read from the accepted index, counting a link only as an act that stands: it was
/// written on the grant its tag carries, by that grant's holder, and the grant stands, as
/// does the link itself where the grant is an administrator's seat. Validation checks the
/// link carried a grant that may change a status, but cannot see that a list has since
/// dropped its author; so an administrator removed with a cut-off cannot accept an
/// organisation the others turned down.
///
/// Limits, stated: the acceptance rests on its author's standing as any admin act does,
/// so if the administrator who accepted is later dropped by a list whose cut-off for them
/// lies before the acceptance, or their chain reads as forked, the organisation stops
/// counting as accepted until another accepts it. Each check reads the whole accepted
/// index for organisations, which grows with the network.
/// A revocation of the grant in the tag is not checked, as for grants generally. Anyone
/// can tombstone an accepted-index link, which switches seats off, never on. And the
/// status index the interface reads (`check_if_entity_is_accepted`) still counts any link,
/// so a forged acceptance shows as accepted there while seating nobody.
fn organization_accepted(lines: &mut Lines, organization: &ActionHash) -> ExternResult<bool> {
  Ok(acceptance_of(lines, organization, true)?.accepted)
}

/// Whether an organisation is accepted, and the records its standing acceptances approved
/// (`accepted_tag`). With `first_only`, stops at the first standing acceptance.
fn acceptance_of(
  lines: &mut Lines,
  organization: &ActionHash,
  first_only: bool,
) -> ExternResult<OrganizationAcceptance> {
  let target: AnyLinkableHash = organization.clone().into();
  let mut acceptance = OrganizationAcceptance::default();
  for link in crate::status::get_accepted_entities("organizations".to_string())? {
    if link.target != target {
      continue;
    }
    let Ok((hash, approved)) = accepted_from_tag(&link.tag) else {
      continue;
    };
    let Ok(grant) = grant_at(&hash) else {
      continue;
    };
    if grant.holder != link.author {
      continue;
    }
    if let Some(scope) = lines.seat_scope(&grant)? {
      let line = lines.loaded(&scope)?;
      if !cites_the_line(line, &grant)? || !act_stands_in(line, &link.create_link_hash)? {
        continue;
      }
    }
    if !stands_on_its_authority(lines, &hash, &grant)? {
      continue;
    }
    acceptance.accepted = true;
    acceptance.approved.extend(approved);
    if first_only {
      break;
    }
  }
  Ok(acceptance)
}

/// Whether an organisation counts as accepted, and the records its standing acceptances
/// approved (spike for #616), for the organisation's readers.
#[hdk_extern]
pub fn organization_acceptance(organization: ActionHash) -> ExternResult<OrganizationAcceptance> {
  acceptance_of(&mut Lines::default(), &organization, false)
}

/// Whether an edit of an organisation with lists stands on the grant it carries (spike
/// for #616, Sam, 3 December): the grant is a coordinator seat for that organisation
/// held by the edit's author, the seat cites the organisation's line, the edit stands as
/// an act on that line, and the seat stands on its authority. Validation checks only
/// that the grant is a coordinator grant for the organisation; it cannot see that a list
/// has since dropped its holder, so readers ask this before they show an edit.
#[hdk_extern]
pub fn organization_edit_stands(input: OrganizationEditInput) -> ExternResult<bool> {
  let mut lines = Lines::default();
  let Ok(grant) = grant_at(&input.grant) else {
    return Ok(false);
  };
  if grant.holder != input.author
    || grant.scope.as_ref() != Some(&input.organization)
    || !matches!(grant.parsed_role(), Ok(Role::OrgCoordinator))
  {
    return Ok(false);
  }
  let Some(scope) = lines.seat_scope(&grant)? else {
    return Ok(false);
  };
  let line = lines.loaded(&scope)?;
  if !cites_the_line(line, &grant)? || !act_stands_in(line, &input.edit)? {
    return Ok(false);
  }
  stands_on_its_authority(&mut lines, &input.grant, &grant)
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
pub fn authority_for(
  role: Role,
  scope: &Option<ActionHash>,
  holder: &AgentPubKey,
) -> ExternResult<Authority> {
  // On a founded network (spike for #616) an administrator takes a seat on a list
  // (`take_seat`); validation refuses an admin grant written by anyone else.
  if role == Role::Admin && DnaProperties::get_founding_quorum()?.is_some() {
    return Err(AdministrationError::AdminSeatedByList.into());
  }
  // Nor, in an organisation with lists, a coordinator.
  if role == Role::OrgCoordinator && matches!(founding_for(scope)?, Ok(Some(_))) {
    return Err(AdministrationError::CoordinatorSeatedByList.into());
  }
  let me = my_pubkey()?;
  if let Some(grant) = can_local(&me, &Ability::Grant(role), scope)? {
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

/// Gives an agent a role, resting on the caller's authority. Returns the grant
/// already held if there is one, so a second grant is never written for the
/// same role and scope.
#[hdk_extern]
pub fn grant_role(input: GrantRoleInput) -> ExternResult<ActionHash> {
  // The caller's authority first: who holds what is not told to someone who may not grant it.
  let authority = authority_for(input.role, &input.scope, &input.holder)?;
  if let Some(existing) = live_grants_of(&input.holder)?
    .into_iter()
    .find(|(_, g)| g.parsed_role() == Ok(input.role) && g.scope == input.scope)
  {
    return Ok(existing.0);
  }
  write_grant(input.role, input.holder, input.scope, authority)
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
  if role == Role::Admin && DnaProperties::get_founding_quorum()?.is_some() {
    // Validation refuses it too; this says so before anything is written (spike for #616).
    return Err(AdministrationError::AdminRemovedByList.into());
  }
  if role == Role::OrgCoordinator && matches!(founding_for(&grant.scope)?, Ok(Some(_))) {
    return Err(AdministrationError::CoordinatorSeatedByList.into());
  }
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

/// Every live grant an agent holds, as records, for the interface.
#[hdk_extern]
pub fn get_agent_grants(agent: AgentPubKey) -> ExternResult<Vec<Record>> {
  live_grants_of(&agent)?
    .into_iter()
    .map(|(hash, _)| {
      get(hash, GetOptions::default())?
        .ok_or_else(|| CommonError::RecordNotFound("grant".to_string()).into())
    })
    .collect()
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

/// Spike for #616: the caller takes the seat an admin list offers them, by writing their
/// own grant citing it. The list is the invitation and the grant the acceptance; nobody
/// else can write it. The app offers only the latest list, and only if it names the
/// caller. Validation alone would accept a seat on any list that names them; the read side
/// counts it while that list is on the line and the latest list names them too.
#[hdk_extern]
pub fn take_seat(list_hash: ActionHash) -> ExternResult<ActionHash> {
  let me = my_pubkey()?;
  // Read by shape only: if the record is not an admin list, validation refuses the seat.
  let list = get(list_hash.clone(), GetOptions::network())?
    .and_then(|record| record.entry().to_app_option::<AdminList>().ok().flatten())
    .ok_or(CommonError::RecordNotFound("the admin list".to_string()))?;
  let role = list_role(&list.scope);
  // A seat the caller already holds in this scope, on a list still on its line: an admin
  // grant that merely covers this scope is not one, nor is a seat on an older line.
  let line = followed(&list.scope)?;
  for (hash, grant) in live_grants_of(&me)? {
    if grant.parsed_role() == Ok(role)
      && grant.scope == list.scope
      && cites_the_line(&line, &grant)?
    {
      return Ok(hash);
    }
  }
  match line.latest() {
    LatestAdminList::One { list: latest, .. }
      if latest.content()? == list.content()? && latest.members.contains(&me) => {}
    _ => return Err(AdministrationError::NotOnLatestList.into()),
  }
  write_grant(role, me, list.scope.clone(), Authority::List(list_hash))
}

/// How an agent's chain looks from here: the input to the read-side rule, applied
/// in `seat_allowed_in`, under which an agent whose chain reads as forked or invalid,
/// or who is warranted, holds no seat (#616 spike). A second chain for
/// the same key, as a reinstall with that key makes, reads as forked; a branch
/// from a shared earlier action is also warranted, and peers block its author.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ChainStanding {
  pub forked: bool,
  pub invalid: bool,
  pub warrants: usize,
}

impl ChainStanding {
  pub fn sound(&self) -> bool {
    !self.forked && !self.invalid && self.warrants == 0
  }
}

/// Read from this node's own store and from the authorities it asks: a fork
/// or a warrant seen by either counts.
#[hdk_extern]
pub fn chain_standing(agent: AgentPubKey) -> ExternResult<ChainStanding> {
  let mut standing = ChainStanding {
    forked: false,
    invalid: false,
    warrants: 0,
  };
  for options in [GetOptions::local(), GetOptions::network()] {
    let activity = get_agent_activity(
      agent.clone(),
      ChainQueryFilter::new(),
      ActivityRequest::Status,
      options,
    )?;
    standing.forked |= matches!(activity.status, ChainStatus::Forked(_));
    standing.invalid |= matches!(activity.status, ChainStatus::Invalid(_));
    standing.warrants = standing.warrants.max(activity.warrants.len());
  }
  Ok(standing)
}

/// Whether a seat cites a list on the line this network follows (spike for #616): a seat
/// taken on a rival side of a fork, or on a list nobody follows, counts for nothing even
/// if the latest list names its holder. Copies of a list share its content, so a seat on
/// any copy counts. A grant that is not a seat never seats an administrator here.
fn cites_the_line(lists: &Followed, grant: &RoleGrant) -> ExternResult<bool> {
  let Authority::List(cited) = &grant.authority else {
    return Ok(false);
  };
  // Read by shape only: a seat passed validation, which checked the cited record is an
  // admin list (`load_admin_list`).
  let Some(record) = get(cited.clone(), GetOptions::default())? else {
    return Ok(false);
  };
  let Ok(Some(list)) = record.entry().to_app_option::<AdminList>() else {
    return Ok(false);
  };
  let content = list.content()?;
  for (_, on_line) in &lists.line {
    if on_line.content()? == content {
      return Ok(true);
    }
  }
  Ok(false)
}

/// Whether a grant still stands on what authorised it (spike for #616). Walk up the
/// chain of grants: every grant made on a seat's authority (an administrator's, or a
/// coordinator's in an organisation with lists) must stand on that seat's line
/// (`act_stands_in`), and the seat must cite a list on it, so someone a list dropped with
/// a cut-off cannot pass authority on through a grant she made later, however many steps
/// below it. A grant above that cannot be fetched counts as not standing. A scope's lists
/// are read only if an act of one of its seats is found.
fn stands_on_its_authority(
  lines: &mut Lines,
  hash: &ActionHash,
  grant: &RoleGrant,
) -> ExternResult<bool> {
  let (mut at, mut current) = (hash.clone(), grant.clone());
  loop {
    let Authority::Grant(parent) = &current.authority else {
      return Ok(true);
    };
    let Ok(above) = grant_at(parent) else {
      return Ok(false);
    };
    if let Some(scope) = lines.seat_scope(&above)? {
      let line = lines.loaded(&scope)?;
      if !cites_the_line(line, &above)? || !act_stands_in(line, &at)? {
        return Ok(false);
      }
    }
    at = parent.clone();
    current = above;
  }
}

/// Where the admin lists stand (spike for #616).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum LatestAdminList {
  /// No list yet. On a founded network nobody holds a seat until list 0 exists.
  NoneYet,
  One {
    hash: ActionHash,
    list: AdminList,
  },
  /// Two different lists follow the same list (or two different first lists exist), and
  /// the founders have signed neither or both. Nobody holds a seat by the lists until the
  /// founders sign one side.
  Contested {
    number: u32,
  },
  /// More lists than a check will follow: nobody holds a seat by them.
  TooMany,
}

/// Whether the founders' quorum signed this list. Validation checked that a quorum of one
/// kind or the other signed it; here each founder's signature is checked.
fn founders_signed(list: &AdminList) -> ExternResult<bool> {
  match founding_for(&list.scope)? {
    Ok(Some(founding)) => founders_signed_list(list, &founding, dna_info()?.hash),
    _ => Ok(false),
  }
}

/// The line of admin lists this network follows (spike for #616).
struct Followed {
  /// From list 0 to the last list everyone agrees on, one record of each.
  line: Vec<(ActionHash, AdminList)>,
  /// Where two different lists follow the last list of the line, the number at which
  /// they do and each side followed on down as a line of its own.
  contest: Option<(u32, Vec<Followed>)>,
  /// More lists than a check will read or follow: then nobody holds a seat by the lists,
  /// and no act resting on an administrator stands. Failing closed, an attacker who
  /// writes lists without end can stop administration, never take it.
  over_budget: bool,
}

/// The most distinct admin lists a check reads on its way down the tree, contests
/// included. A spike value. Copies of a list count once, and once the founders sign a
/// side at a level only that side is read, so this binds only a contest the founders
/// have not settled.
const MAX_LISTS_FOLLOWED: usize = 128;

impl Followed {
  /// Contested or past the read bound: nobody holds a seat on this line.
  fn unsettled(&self) -> bool {
    self.contest.is_some() || self.over_budget
  }

  fn latest(&self) -> LatestAdminList {
    if self.over_budget {
      return LatestAdminList::TooMany;
    }
    match (&self.contest, self.line.last()) {
      (Some((number, _)), _) => LatestAdminList::Contested { number: *number },
      (None, Some((hash, list))) => LatestAdminList::One {
        hash: hash.clone(),
        list: list.clone(),
      },
      (None, None) => LatestAdminList::NoneYet,
    }
  }

  /// Every cut-off a list on this line recorded for the agent. A key dropped more than
  /// once is held to each: an act stands only at or before all of them.
  fn cut_offs_of(&self, agent: &AgentPubKey) -> Vec<&CutOff> {
    self
      .line
      .iter()
      .filter_map(|(_, list)| list.removed.iter().find(|cut| &cut.agent == agent))
      .collect()
  }
}

/// The lists form a tree, each naming the one it follows and indexed under it. From the
/// first, follow the one list that comes next; copies of a list count as that list. Where
/// the founders' quorum signed any list at a level, only those lists are read, so the
/// founders settle a fork by signing a copy of one side at that level. If two different
/// lists remain, the lists are contested from there, and each side is followed on as a
/// line of its own. Nothing undoes the founders signing both: a limit of this spike. A
/// rival line, started from an old list by a majority of that list, is such a fork,
/// however long it grows.
///
/// Nor is there an end to a founders' signature: a list the founders signed and held back
/// can be published later and override the list at its level, with everything built on
/// it. So the founders' signing tool never holds a list that has its quorum but is not
/// published: the signature that completes the quorum is made and the list published in
/// one step, and part-signed lists that are abandoned are discarded. A time limit would
/// bind honest software only, since a record's author writes its timestamp.
fn followed(scope: &Option<ActionHash>) -> ExternResult<Followed> {
  let mut budget = MAX_LISTS_FOLLOWED;
  follow(Vec::new(), first_lists_base(scope), &mut budget)
}

/// The lists that come next with one content, as their index links describe them.
struct Group {
  content: EntryHash,
  /// The founders' quorum signed a copy.
  by_founders: bool,
  /// A few of its records, to read the list from: one readable record is enough.
  targets: Vec<ActionHash>,
}

/// How many records of one content a check keeps to read it from. Copies made by
/// dropping signatures, or written again under new records, add nothing beyond these.
const RECORDS_KEPT: usize = 4;

/// The lists that come next after the list at `base`, grouped by content from the index
/// tags alone, with no record fetched. If the founders signed any of them, only the
/// groups holding a list they signed.
fn next_lists(base: &AnyLinkableHash) -> ExternResult<Vec<Group>> {
  let mut groups: Vec<Group> = Vec::new();
  for link in links_from(base.clone(), LinkTypes::AdminLists)? {
    let (Some(target), Some(tag)) =
      (link.target.into_action_hash(), parse_admin_list_tag(&link.tag))
    else {
      continue;
    };
    match groups.iter_mut().find(|group| group.content == tag.content) {
      Some(group) => {
        group.by_founders |= tag.by_founders;
        if group.targets.len() < RECORDS_KEPT {
          group.targets.push(target);
        }
      }
      None => groups.push(Group {
        content: tag.content,
        by_founders: tag.by_founders,
        targets: vec![target],
      }),
    }
  }
  if groups.iter().any(|group| group.by_founders) {
    groups.retain(|group| group.by_founders);
  }
  Ok(groups)
}

/// The list a group says, read from one of its records.
fn read_group(group: &Group) -> ExternResult<Option<(ActionHash, AdminList)>> {
  for target in &group.targets {
    if let Some(record) = get(target.clone(), GetOptions::default())? {
      if let Ok(Some(list)) = record.entry().to_app_option::<AdminList>() {
        return Ok(Some((target.clone(), list)));
      }
    }
  }
  Ok(None)
}

fn follow(
  mut line: Vec<(ActionHash, AdminList)>,
  // Where the lists that come next are indexed: the anchor, then the content of the list
  // followed so far, which every copy of it shares.
  mut base: AnyLinkableHash,
  budget: &mut usize,
) -> ExternResult<Followed> {
  loop {
    let groups = next_lists(&base)?;
    if groups.len() > *budget {
      return Ok(Followed {
        line,
        contest: None,
        over_budget: true,
      });
    }
    *budget -= groups.len();
    let mut sides: Vec<((ActionHash, AdminList), AnyLinkableHash)> = Vec::new();
    for group in &groups {
      if let Some(read) = read_group(group)? {
        sides.push((read, group.content.clone().into()));
      }
    }
    match sides.len() {
      0 => {
        return Ok(Followed {
          line,
          contest: None,
          over_budget: false,
        })
      }
      1 => {
        let (read, content) = sides.remove(0);
        line.push(read);
        base = content;
      }
      _ => {
        let number = sides[0].0 .1.number;
        let mut each = Vec::new();
        for (read, content) in sides {
          let mut own = line.clone();
          own.push(read);
          each.push(follow(own, content, budget)?);
        }
        return Ok(Followed {
          line,
          contest: Some((number, each)),
          over_budget: false,
        });
      }
    }
  }
}

/// Where the network's admin lists stand.
#[hdk_extern]
pub fn latest_admin_list(_: ()) -> ExternResult<LatestAdminList> {
  Ok(followed(&None)?.latest())
}

/// Where a scope's lists stand: the network's for `None`, an organisation's coordinator
/// lists for its hash.
#[hdk_extern]
pub fn latest_list_of(scope: Option<ActionHash>) -> ExternResult<LatestAdminList> {
  Ok(followed(&scope)?.latest())
}

/// Writes an admin list and indexes it. Its signatures carry its authority; validation
/// checks them.
#[hdk_extern]
pub fn publish_admin_list(list: AdminList) -> ExternResult<ActionHash> {
  let base: AnyLinkableHash = match &list.previous {
    None => first_lists_base(&list.scope),
    Some(previous) => get(previous.clone(), GetOptions::network())?
      .and_then(|record| record.entry().to_app_option::<AdminList>().ok().flatten())
      .ok_or(CommonError::RecordNotFound("the list this one follows".to_string()))?
      .content()?
      .into(),
  };
  let tag = admin_list_tag(&AdminListTag {
    by_founders: founders_signed(&list)?,
    entry: hash_entry(&list)?,
    content: list.content()?,
  });
  let hash = create_entry(EntryTypes::AdminList(list))?;
  create_link(base, hash.clone(), LinkTypes::AdminLists, tag)?;
  Ok(hash)
}

/// How far an agent's chain has reached, as this node sees it: the cut-off a list
/// records when it drops them. A stale view gives an earlier point, which is stricter.
#[hdk_extern]
pub fn cut_off_for(agent: AgentPubKey) -> ExternResult<Option<CutOff>> {
  let activity = get_agent_activity(
    agent.clone(),
    ChainQueryFilter::new(),
    ActivityRequest::Full,
    GetOptions::network(),
  )?;
  let cut = |seq: u32, action: ActionHash| CutOff {
    agent: agent.clone(),
    seq,
    action,
  };
  Ok(match activity.status {
    // A sound chain is cut at its head.
    ChainStatus::Valid(head) => Some(cut(head.action_seq, head.hash)),
    // A forked chain is cut where its branches last agree, so no act on either branch
    // after the fork stands. A second chain from genesis shares nothing: cut at its first
    // record, so nothing after it stands.
    ChainStatus::Forked(fork) if fork.fork_seq == 0 => Some(cut(0, fork.first_action)),
    ChainStatus::Forked(fork) => {
      let Some(record) = get(fork.first_action, GetOptions::network())? else {
        return Ok(None);
      };
      record
        .action()
        .prev_action()
        .cloned()
        .map(|previous| cut(fork.fork_seq - 1, previous))
    }
    // Otherwise only an unambiguous highest record will do.
    _ => activity
      .highest_observed
      .and_then(|highest| match highest.hash.as_slice() {
        [only] => Some(cut(highest.action_seq, only.clone())),
        _ => None,
      }),
  })
}

/// Whether an agent's admin grant may count now, on a founded network: their chain reads
/// sound, the latest list names them, and no list on the line has dropped them, since a
/// dropped key stays dropped (an administrator who comes back does so with a new key).
/// Before list 0, and while the lists are contested, nobody holds a seat. The read-side
/// rule; `cites_the_line` adds that the seat itself rests on a list on the line.
fn seat_allowed_in(lists: &Followed, agent: &AgentPubKey) -> ExternResult<bool> {
  if !chain_standing(agent.clone())?.sound() {
    return Ok(false);
  }
  Ok(match lists.latest() {
    // Before list 0 nobody is seated: every seat cites a list.
    LatestAdminList::NoneYet => false,
    LatestAdminList::One { list, .. } => {
      list.members.contains(agent) && lists.cut_offs_of(agent).is_empty()
    }
    LatestAdminList::Contested { .. } | LatestAdminList::TooMany => false,
  })
}

/// Why someone the latest admin list names holds no seat (spike for #616).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Unseated {
  /// No live seat of theirs cites a list on the line: named, but never accepted.
  NeverTookSeat,
  /// A list on the line dropped them before; a dropped key stays dropped.
  DroppedEarlier,
  /// Their chain reads as forked or invalid, or they are warranted.
  ChainNotSound,
  /// The organisation is not accepted yet, so its lists seat nobody.
  OrganizationNotAccepted,
}

/// The members of the latest list of a scope who hold no seat, and why (spike for #616).
/// For an organisation not yet accepted, every member, for that reason. Each
/// still counts towards the majority the next list needs, so the screen for drafting the
/// next list leaves them off by default and shows them (Sam, 2 December). Empty before
/// list 0 and while the lists are contested or past the read bound, when nobody is seated.
#[hdk_extern]
pub fn named_but_unseated(scope: Option<ActionHash>) -> ExternResult<Vec<(AgentPubKey, Unseated)>> {
  let lists = followed(&scope)?;
  let LatestAdminList::One { list, .. } = lists.latest() else {
    return Ok(Vec::new());
  };
  let role = list_role(&list.scope);
  if let Some(organization) = &scope {
    let mut lines = Lines::default();
    if !organization_accepted(&mut lines, organization)? {
      return Ok(
        list
          .members
          .iter()
          .map(|member| (member.clone(), Unseated::OrganizationNotAccepted))
          .collect(),
      );
    }
  }
  let mut unseated = Vec::new();
  for member in &list.members {
    if !lists.cut_offs_of(member).is_empty() {
      unseated.push((member.clone(), Unseated::DroppedEarlier));
      continue;
    }
    if !chain_standing(member.clone())?.sound() {
      unseated.push((member.clone(), Unseated::ChainNotSound));
      continue;
    }
    let mut took = false;
    for (_, grant) in live_grants_of(member)? {
      if grant.parsed_role() == Ok(role)
        && grant.scope == list.scope
        && cites_the_line(&lists, &grant)?
      {
        took = true;
        break;
      }
    }
    if !took {
      unseated.push((member.clone(), Unseated::NeverTookSeat));
    }
  }
  Ok(unseated)
}

/// Whether an agent holds an administrator's seat now: a live admin grant that counts.
#[hdk_extern]
pub fn holds_seat(agent: AgentPubKey) -> ExternResult<bool> {
  Ok(can_local(&agent, &Ability::Administer, &None)?.is_some())
}

/// Whether an administrator's act still stands (spike for #616): see `act_stands_in`.
#[hdk_extern]
pub fn act_stands(act: ActionHash) -> ExternResult<bool> {
  act_stands_in(&followed(&None)?, &act)
}

/// Input to `holds_coordinator_seat`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CoordinatorSeatInput {
  pub agent: AgentPubKey,
  pub organization: ActionHash,
}

/// Whether an agent coordinates an organisation now: a live coordinator grant that counts.
/// `Dissolve` is the ability a coordinator grant covers and no network role does.
#[hdk_extern]
pub fn holds_coordinator_seat(input: CoordinatorSeatInput) -> ExternResult<bool> {
  Ok(can_local(&input.agent, &Ability::Dissolve, &Some(input.organization))?.is_some())
}

/// Whether an act counts on the lists. While they are contested it must stand on every
/// side, since which side is honest is not known: a removed administrator who signs a
/// rival list can hold back the acts in dispute until the founders settle it, but cannot
/// bring her own back. On one line: if a list on it dropped the author, the act must come
/// at or before the cut-off recorded, on the branch it names, even if a later list names
/// them again; otherwise the author is on the latest list (or no list exists yet) and
/// their chain is sound.
fn act_stands_in(lists: &Followed, act: &ActionHash) -> ExternResult<bool> {
  let Some(record) = get(act.clone(), GetOptions::default())? else {
    return Ok(false);
  };
  let author = record.action().author().clone();
  let seq = record.action().action_seq();
  let mut sound: Option<bool> = None;
  stands_on(lists, act, &author, seq, &mut sound)
}

fn stands_on(
  lists: &Followed,
  act: &ActionHash,
  author: &AgentPubKey,
  seq: u32,
  sound: &mut Option<bool>,
) -> ExternResult<bool> {
  if lists.over_budget {
    return Ok(false);
  }
  if let Some((_, sides)) = &lists.contest {
    for side in sides {
      if !stands_on(side, act, author, seq, sound)? {
        return Ok(false);
      }
    }
    return Ok(true);
  }
  let cuts = lists.cut_offs_of(author);
  if !cuts.is_empty() {
    for cut in cuts {
      if !at_or_before(cut, act, seq)? {
        return Ok(false);
      }
    }
    return Ok(true);
  }
  if let Some((_, list)) = lists.line.last() {
    if !list.members.contains(author) {
      return Ok(false);
    }
  }
  Ok(match sound {
    Some(sound) => *sound,
    None => *sound.insert(chain_standing(author.clone())?.sound()),
  })
}

/// Whether an act at `seq` is the cut-off or one of its ancestors: one query to the
/// author's activity authorities for the records from the cut-off back to the act, which
/// reads no further than the act. The query follows the cut-off's own branch, so a record
/// on another branch is never found. If they cannot answer, the act does not stand.
fn at_or_before(cut: &CutOff, act: &ActionHash, seq: u32) -> ExternResult<bool> {
  if seq > cut.seq {
    return Ok(false);
  }
  let filter = ChainFilter::until_hash(cut.action.clone(), act.clone());
  let Ok(activity) = must_get_agent_activity(cut.agent.clone(), filter) else {
    return Ok(false);
  };
  Ok(activity.iter().any(|record| &record.action.hashed.hash == act))
}

