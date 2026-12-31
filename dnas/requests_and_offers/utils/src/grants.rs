//! The chain of grants: what every integrity zome needs to check a role act.
//!
//! A `RoleGrant` says that one agent holds one role, in one scope, and what
//! authorised it: the progenitor's signature for the first administrators, or
//! the grant of the person who wrote it, one step up the chain. Every write
//! that needs a role carries the hash of the grant it relies on, and its
//! validator checks that grant with [`check_act`]. A validator checks one step
//! only: `must_get_valid_record` returns a grant only once that grant has
//! itself passed validation, so the step above was checked by whoever
//! validated it.
//!
//! The entry types are registered in `administration_integrity`. The structs
//! and checks live here because six integrity zomes run the same check, and
//! each already depends on this crate.
//!
//! What validation cannot see: a revocation. Validation can prove a grant
//! exists and is valid; it cannot prove that no `RoleRevocation` names it.
//! Revoked holders are refused by the app (`can` in the administration
//! coordinator ignores revoked grants) and caught on read, not by the network.

use std::{fmt::Display, str::FromStr};

use hdk::prelude::*;

use crate::{
  errors::{CommonError, GrantValidationError, InvitationValidationError},
  external_local_call, DnaProperties,
};

/// The integrity zome that registers `RoleGrant` and `RoleRevocation`, as named
/// in `dnas/requests_and_offers/workdir/dna.yaml`. A validator in another zome
/// finds its index by this name in `dna_info().zome_names`, so an entry of the
/// same shape written under another zome's type is not mistaken for a grant.
pub const ADMINISTRATION_INTEGRITY_ZOME: &str = "administration_integrity";

/// `RoleGrant`'s position in `administration_integrity::EntryTypes`, after
/// `Status`. Checked by a unit test in that crate.
pub const ROLE_GRANT_ENTRY_INDEX: u8 = 1;

/// `RoleRevocation`'s position in `administration_integrity::EntryTypes`.
pub const ROLE_REVOCATION_ENTRY_INDEX: u8 = 2;

/// The index of `Invitation` in the administration integrity zome's entry
/// types, after `RoleRevocation`.
pub const INVITATION_ENTRY_INDEX: u8 = 3;

/// The integrity zome that holds a person's User record and the `UserAgents`
/// links that name their devices.
pub const USERS_ORGANIZATIONS_INTEGRITY_ZOME: &str = "users_organizations_integrity";

/// The index of `UserAgents` in that zome's link types. Pinned by a test there.
pub const USER_AGENTS_LINK_INDEX: u8 = 3;

/// The index of `User` in that zome's entry types. Pinned by a test there.
pub const USER_ENTRY_INDEX: u8 = 0;

/// The roles the chain of grants knows so far. Stored on the entry as a string, like
/// `Status.status_type`, so the schema does not change when a role is added.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
  /// Configures and runs the network. Granted by the progenitor key or an admin.
  Admin,
  /// Supports members and handles cases. Granted by an admin or a steward.
  Steward,
  /// An accepted member. Issued when a member is accepted, revoked when they
  /// are rejected or suspended.
  Member,
  /// A coordinator of one organisation; the scope names it.
  OrgCoordinator,
}

impl Display for Role {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(match self {
      Role::Admin => "admin",
      Role::Steward => "steward",
      Role::Member => "member",
      Role::OrgCoordinator => "org_coordinator",
    })
  }
}

impl FromStr for Role {
  type Err = GrantValidationError;

  fn from_str(s: &str) -> Result<Self, Self::Err> {
    match s {
      "admin" => Ok(Role::Admin),
      "steward" => Ok(Role::Steward),
      "member" => Ok(Role::Member),
      "org_coordinator" => Ok(Role::OrgCoordinator),
      _ => Err(GrantValidationError::UnknownRole(s.to_string())),
    }
  }
}

/// What authorised a grant.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Authority {
  /// The progenitor key named in the DNA properties signed this grant's
  /// [`GrantBody`]. The root of every chain; it may grant `admin` only.
  Progenitor { signature: Signature },
  /// The granter's own grant, one step up.
  Grant(ActionHash),
  /// An invitation, accepted: the holder writes this grant themselves
  /// (ruling 46). `device` is the `UserAgents` link from the invited person's
  /// User record to the accepting key, which proves the key is theirs.
  Invitation { invitation: ActionHash, device: ActionHash },
}

/// What an invitation offers.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Offer {
  /// A role, with its scope: an organisation's original hash for
  /// `org_coordinator`, none for a network role.
  Role { role: String, scope: Option<ActionHash> },
  /// Membership of an organisation, by its original hash.
  Membership { organization: ActionHash },
}

/// An offer of a role or a membership to one person, by someone who could give
/// it. The person accepts by writing it themselves, once per device (ruling 46).
/// Withdrawn by deleting it, which only the read side sees.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Invitation {
  /// The invited person's User record, original hash.
  pub invitee: ActionHash,
  pub offer: Offer,
  /// The inviter's grant, held by the invitation's author.
  pub grant: ActionHash,
}

/// One agent holding one role in one scope, and what authorised it.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct RoleGrant {
  /// A [`Role`], as its string.
  pub role: String,
  /// The agent who holds the role. Acts carrying this grant are written by
  /// this key, and nobody else.
  pub holder: AgentPubKey,
  /// `None` for the network; an organisation's original action hash for
  /// `org_coordinator`.
  pub scope: Option<ActionHash>,
  pub authority: Authority,
}

impl RoleGrant {
  pub fn body(&self) -> GrantBody {
    GrantBody {
      role: self.role.clone(),
      holder: self.holder.clone(),
      scope: self.scope.clone(),
    }
  }

  pub fn parsed_role(&self) -> Result<Role, GrantValidationError> {
    Role::from_str(&self.role)
  }
}

/// The part of a grant the progenitor signs. Kept as its own struct so the
/// signed bytes are the same on both sides, and so a membrane invite can be
/// signed and verified the same way later.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct GrantBody {
  pub role: String,
  pub holder: AgentPubKey,
  pub scope: Option<ActionHash>,
}

/// A grant withdrawn. The grant stands as a record; acts made while it was
/// held stand. The revoker's own grant must be one that may grant the revoked
/// role.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct RoleRevocation {
  /// The grant withdrawn.
  pub grant: ActionHash,
  /// The revoker's grant.
  pub authority: ActionHash,
  pub reason: String,
}

/// Who may grant what, checked one step up. From the 18 October rulings:
/// the progenitor key grants the first admin (see [`Authority::Progenitor`]);
/// an admin grants admin, steward, member and any organisation's coordinator;
/// a steward grants steward, member, and an organisation's coordinator (its
/// first, on approval); a coordinator grants coordinator for the same
/// organisation.
pub fn may_grant(
  granter: Role,
  granter_scope: &Option<ActionHash>,
  role: Role,
  scope: &Option<ActionHash>,
) -> bool {
  match granter {
    Role::Admin => granter_scope.is_none(),
    Role::Steward => granter_scope.is_none() && role != Role::Admin,
    Role::OrgCoordinator => {
      granter_scope.is_some() && role == Role::OrgCoordinator && scope == granter_scope
    }
    Role::Member => false,
  }
}

/// The integrity zome a network has when it runs the stewarding module.
pub const STEWARDING_INTEGRITY_ZOME: &str = "stewarding_integrity";

/// Whether this DNA includes the stewarding module. Read from the DNA's own
/// zome list, which is fixed at genesis, so every peer gives the same answer.
pub fn stewarding_present() -> ExternResult<bool> {
  Ok(
    dna_info()?
      .zome_names
      .iter()
      .any(|name| name.0.as_ref() == STEWARDING_INTEGRITY_ZOME),
  )
}

/// Whether a role can be held on this network. The steward role comes with
/// the stewarding module and exists nowhere else: a network without it is run
/// by its administrators alone.
pub fn role_available(role: Role, stewarding: bool) -> bool {
  role != Role::Steward || stewarding
}

/// Whether a role needs a scope. Only an organisation's coordinator does.
pub fn scope_fits(role: Role, scope: &Option<ActionHash>) -> bool {
  match role {
    Role::OrgCoordinator => scope.is_some(),
    _ => scope.is_none(),
  }
}

/// What a caller wants to do. `can` turns this into the roles that permit it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Ability {
  /// Run the network: service types, mediums of exchange, any listing.
  Administer,
  /// Accept, reject or suspend a member or an organisation.
  ChangeStatus,
  /// Post, show interest, agree: what an accepted member does.
  Participate,
  /// Edit an organisation's profile and name its contact person. The scope
  /// names it, as for every organisation ability below. Each is held by the
  /// organisation's coordinators and by every steward and administrator.
  ManageOrganisation,
  /// Add a member to an organisation.
  AddMembers,
  /// Remove a member from an organisation.
  RemoveMembers,
  /// Post a listing in an organisation's name. Enforced on listings in
  /// stewarding step 3 (ruling 29).
  PostForOrganisation,
  /// Edit or archive an organisation's listings, whoever wrote them. Enforced
  /// on listings in stewarding step 3 (ruling 38).
  ManageListings,
  /// Remove or restore anyone's listing, with a reason (ruling 53). A network
  /// ability: administrators, and stewards where the stewarding module is on.
  ModerateListings,
  /// Delete an organisation. The scope names it. A coordinator of that
  /// organisation only: a network role does not cover it, so nobody outside
  /// an organisation removes it on their own word.
  Dissolve,
  /// Give someone this role.
  Grant(Role),
}

/// The roles that permit an ability. `Grant` is answered by [`may_grant`]
/// instead, because the answer depends on the scope of both grants.
pub fn roles_for(ability: &Ability) -> Vec<Role> {
  match ability {
    Ability::Administer => vec![Role::Admin],
    Ability::ChangeStatus => vec![Role::Admin, Role::Steward],
    Ability::Participate => vec![Role::Member],
    // An organisation's coordinators hold every organisation ability, and
    // the network roles hold them all too, for every organisation, so
    // permissions cascade: administrator, steward (where the stewarding module
    // is on), coordinator (rulings 21, 45). Role bundles will carry subsets
    // (ruling 25).
    Ability::ManageOrganisation
    | Ability::AddMembers
    | Ability::RemoveMembers
    | Ability::PostForOrganisation
    | Ability::ManageListings => vec![Role::OrgCoordinator, Role::Steward, Role::Admin],
    Ability::ModerateListings => vec![Role::Admin, Role::Steward],
    Ability::Dissolve => vec![Role::OrgCoordinator],
    Ability::Grant(_) => vec![Role::Admin, Role::Steward, Role::OrgCoordinator],
  }
}

/// Whether a grant of `role` in `grant_scope` covers `ability` in `scope`.
/// Network roles cover every scope; an organisation's coordinator covers that
/// organisation only.
pub fn grant_covers(
  role: Role,
  grant_scope: &Option<ActionHash>,
  ability: &Ability,
  scope: &Option<ActionHash>,
) -> bool {
  match ability {
    Ability::Grant(wanted) => may_grant(role, grant_scope, *wanted, scope),
    _ => {
      roles_for(ability).contains(&role)
        && match role {
          Role::OrgCoordinator => grant_scope == scope,
          _ => true,
        }
    }
  }
}

/// Checks a root grant against the progenitor key in the DNA properties: the
/// author is the progenitor, and the signature is the progenitor's over the
/// body. Both, because the signature covers only the body: a signed body
/// written again by someone else would be a second grant that no revocation
/// names.
///
/// `None` when no key is configured: development and Sweettest run that way,
/// and the root is accepted, as Fieldnotes does. That is not a hole, because
/// the properties are part of the DNA hash: a network without a key is a
/// different network from one with it. A released build is meant to carry a
/// key; until the membrane work ships one, a release accepts any root, and
/// the chain of grants records who did what without stopping a modified
/// client.
///
/// This is the one place the progenitor's signature is checked, so a membrane
/// invite (alpha 3) can be verified here too rather than by a second mechanism.
pub fn root_is_valid<D: Serialize + std::fmt::Debug>(
  author: &AgentPubKey,
  signature: &Signature,
  payload: &D,
) -> ExternResult<Option<Result<(), GrantValidationError>>> {
  match DnaProperties::get_progenitor_pubkey()? {
    None => Ok(None),
    Some(progenitor) => {
      // The signature first, then the author: a body nobody signed is refused
      // for the signature, a signed body written by someone else for the author.
      if !verify_signature(progenitor.clone(), signature.clone(), payload)? {
        return Ok(Some(Err(GrantValidationError::RootNotSignedByProgenitor)));
      }
      if author != &progenitor {
        return Ok(Some(Err(GrantValidationError::RootNotWrittenByProgenitor)));
      }
      Ok(Some(Ok(())))
    }
  }
}

/// The index of an integrity zome in this DNA, by name.
fn zome_index_of(zome: &str) -> ExternResult<ZomeIndex> {
  let names = dna_info()?.zome_names;
  let position = names
    .iter()
    .position(|name| name.0.as_ref() == zome)
    .ok_or_else(|| CommonError::InvalidData(format!("{} is not an integrity zome of this DNA", zome)))?;
  Ok(ZomeIndex(position as u8))
}

/// The index of the administration integrity zome in this DNA.
fn administration_zome_index() -> ExternResult<ZomeIndex> {
  zome_index_of(ADMINISTRATION_INTEGRITY_ZOME)
}

/// Whether an action created an entry of the given type in the administration
/// integrity zome.
fn is_administration_entry(action: &Action, entry_index: u8) -> ExternResult<bool> {
  let Some(EntryType::App(def)) = action.entry_type() else {
    return Ok(false);
  };
  Ok(def.zome_index == administration_zome_index()? && def.entry_index == EntryDefIndex(entry_index))
}

/// Whether an action created a person's User record, in the users and
/// organisations integrity zome.
pub fn is_user_record(action: &Action) -> ExternResult<bool> {
  let Some(EntryType::App(def)) = action.entry_type() else {
    return Ok(false);
  };
  Ok(def.zome_index == zome_index_of(USERS_ORGANIZATIONS_INTEGRITY_ZOME)? && def.entry_index == EntryDefIndex(USER_ENTRY_INDEX))
}

/// Whether `grant` is a valid root grant, resting on the progenitor
/// (`Authority::Progenitor`).
pub fn is_root_grant(grant: &ActionHash) -> ExternResult<bool> {
  Ok(matches!(load_grant(grant)?, Ok((RoleGrant { authority: Authority::Progenitor { .. }, .. }, _))))
}

/// A valid `Invitation` and its inviter, or the reason it is not one. As
/// [`load_grant`]: the record passed validation, and its entry type is the
/// administration zome's.
pub fn load_invitation(
  hash: &ActionHash,
) -> ExternResult<Result<(Invitation, AgentPubKey), InvitationValidationError>> {
  let record = must_get_valid_record(hash.clone())?;
  if !is_administration_entry(record.action(), INVITATION_ENTRY_INDEX)? {
    return Ok(Err(InvitationValidationError::NotAnInvitation));
  }
  match record.entry().to_app_option::<Invitation>() {
    Ok(Some(invitation)) => Ok(Ok((invitation, record.action().author().clone()))),
    Ok(None) => Ok(Err(InvitationValidationError::NotAnInvitation)),
    Err(e) => Ok(Err(InvitationValidationError::Unreadable(e.to_string()))),
  }
}

/// Whether `device` is a `UserAgents` link from `person`'s User record to
/// `agent`. Such a link validates only when the User's own author wrote it,
/// and none is ever tombstoned, so it proves the key is that person's.
pub fn device_belongs_to(
  device: &ActionHash,
  person: &ActionHash,
  agent: &AgentPubKey,
) -> ExternResult<Result<(), InvitationValidationError>> {
  let record = must_get_valid_record(device.clone())?;
  let ActionData::CreateLink(link) = &record.action().data else {
    return Ok(Err(InvitationValidationError::DeviceProofNotUserAgents));
  };
  let zome = zome_index_of(USERS_ORGANIZATIONS_INTEGRITY_ZOME)?;
  if link.zome_index != zome || link.link_type != LinkType(USER_AGENTS_LINK_INDEX) {
    return Ok(Err(InvitationValidationError::DeviceProofNotUserAgents));
  }
  if link.base_address != AnyLinkableHash::from(person.clone())
    || link.target_address != AnyLinkableHash::from(agent.clone())
  {
    return Ok(Err(InvitationValidationError::DeviceNotInvitees));
  }
  Ok(Ok(()))
}

/// A link tag that carries an accepted invitation: the invitation, then the
/// device proof, 39 bytes each.
pub fn invitation_tag(invitation: &ActionHash, device: &ActionHash) -> LinkTag {
  let mut bytes = invitation.get_raw_39().to_vec();
  bytes.extend_from_slice(device.get_raw_39());
  LinkTag::new(bytes)
}

/// The invitation and device proof in a tag [`invitation_tag`] wrote.
pub fn invitation_from_tag(
  tag: &LinkTag,
) -> Result<(ActionHash, ActionHash), InvitationValidationError> {
  if tag.0.len() != 78 {
    return Err(InvitationValidationError::TagCarriesNoInvitation);
  }
  let (a, b) = tag.0.split_at(39);
  match (
    ActionHash::try_from_raw_39(a.to_vec()),
    ActionHash::try_from_raw_39(b.to_vec()),
  ) {
    (Ok(invitation), Ok(device)) => Ok((invitation, device)),
    _ => Err(InvitationValidationError::TagCarriesNoInvitation),
  }
}

/// A valid `RoleGrant` and the agent who wrote it, or the reason it is not one.
///
/// `must_get_valid_record` returns only records that passed validation, so a
/// grant found here has itself been checked one step up. The entry type is
/// checked against the administration zome's, so a `RoleGrant`-shaped entry
/// from another zome is refused.
pub fn load_grant(
  hash: &ActionHash,
) -> ExternResult<Result<(RoleGrant, AgentPubKey), GrantValidationError>> {
  let record = must_get_valid_record(hash.clone())?;
  if !is_administration_entry(record.action(), ROLE_GRANT_ENTRY_INDEX)? {
    return Ok(Err(GrantValidationError::NotARoleGrant));
  }
  let grant: RoleGrant = match record.entry().to_app_option() {
    Ok(Some(grant)) => grant,
    Ok(None) => return Ok(Err(GrantValidationError::GrantHasNoEntry)),
    Err(e) => return Ok(Err(GrantValidationError::GrantUnreadable(e.to_string()))),
  };
  Ok(Ok((grant, record.action().author().clone())))
}

/// A valid `RoleRevocation` and the agent who wrote it, or `None` when the
/// record is anything else.
///
/// The twin of [`load_grant`], and for the same reason: an entry is trusted
/// as a revocation only when its action says it is one, in the administration
/// zome. Decoding alone proves nothing, because serde ignores fields it does
/// not know: a pending `Status` with an `authority` field added decodes as a
/// `RoleRevocation`, and a pending `Status` is anyone's to write.
pub fn load_revocation(hash: &ActionHash) -> ExternResult<Option<(RoleRevocation, AgentPubKey)>> {
  let record = must_get_valid_record(hash.clone())?;
  if !is_administration_entry(record.action(), ROLE_REVOCATION_ENTRY_INDEX)? {
    return Ok(None);
  }
  match record.entry().to_app_option::<RoleRevocation>() {
    Ok(Some(revocation)) => Ok(Some((revocation, record.action().author().clone()))),
    _ => Ok(None),
  }
}

/// The check every role-gated write runs: the carried grant exists and is
/// valid, its holder is this act's author, and its role covers this ability in
/// this scope. `Ok(Ok(hash))` is the grant to trust; `Ok(Err(reason))` is the
/// reason to refuse.
pub fn check_act(
  grant: &Option<ActionHash>,
  author: &AgentPubKey,
  ability: &Ability,
  scope: &Option<ActionHash>,
) -> ExternResult<Result<ActionHash, GrantValidationError>> {
  let Some(hash) = grant else {
    return Ok(Err(GrantValidationError::NeedsGrant(format!("{:?}", ability))));
  };
  let (grant, _) = match load_grant(hash)? {
    Ok(found) => found,
    Err(reason) => return Ok(Err(reason)),
  };
  if &grant.holder != author {
    return Ok(Err(GrantValidationError::HeldBySomeoneElse));
  }
  let role = match grant.parsed_role() {
    Ok(role) => role,
    Err(reason) => return Ok(Err(reason)),
  };
  if !grant_covers(role, &grant.scope, ability, scope) {
    return Ok(Err(GrantValidationError::DoesNotCover {
      role: grant.role.clone(),
      ability: format!("{:?}", ability),
    }));
  }
  Ok(Ok(hash.clone()))
}

/// The agent who created an entity: the author of the `Create` at the root of
/// an update chain, reached by following each `Update` back to the action it
/// updated. Every record on the way has passed validation. Bounded by the
/// chain's length.
pub fn creator_of(
  action_hash: &ActionHash,
) -> ExternResult<Result<AgentPubKey, GrantValidationError>> {
  Ok(chain_root(action_hash)?.map(|(_, creator)| creator))
}

/// The root of an update chain and its author, reached the same way.
pub fn chain_root(
  action_hash: &ActionHash,
) -> ExternResult<Result<(ActionHash, AgentPubKey), GrantValidationError>> {
  let mut current = action_hash.clone();
  loop {
    let record = must_get_valid_record(current.clone())?;
    match &record.action().data {
      ActionData::Create(_) => return Ok(Ok((current, record.action().author().clone()))),
      ActionData::Update(update) => current = update.original_action_address.clone(),
      _ => return Ok(Err(GrantValidationError::ChainNotCreatesAndUpdates)),
    }
  }
}

/// Whether `author` may change an entity: its creator, or the holder of a
/// grant for `ability`. The creator needs no grant; anyone else carries one.
pub fn check_author_or_act(
  original: &ActionHash,
  grant: &Option<ActionHash>,
  author: &AgentPubKey,
  ability: &Ability,
  scope: &Option<ActionHash>,
) -> ExternResult<Result<(), GrantValidationError>> {
  match creator_of(original)? {
    Ok(creator) if &creator == author => return Ok(Ok(())),
    Ok(_) => {}
    Err(reason) => return Ok(Err(reason)),
  }
  Ok(check_act(grant, author, ability, scope)?.map(|_| ()))
}

/// A link tag that carries a grant's hash, and the way back.
pub fn grant_tag(grant: &ActionHash) -> LinkTag {
  LinkTag::new(grant.get_raw_39().to_vec())
}

pub fn grant_from_tag(tag: &LinkTag) -> Result<ActionHash, GrantValidationError> {
  ActionHash::try_from_raw_39(tag.0.clone()).map_err(|_| GrantValidationError::TagCarriesNoGrant)
}

/// Input to the administration coordinator's `revoke_roles_of`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct RevokeRolesOfInput {
  pub holder: AgentPubKey,
  pub role: Role,
  pub scope: Option<ActionHash>,
  pub reason: String,
}

/// Input to the administration coordinator's `can`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CanInput {
  pub agent: AgentPubKey,
  pub ability: Ability,
  pub scope: Option<ActionHash>,
  /// Count a grant scoped to an organisation that is not accepted now (suspended,
  /// closed or rejected), so long as its holder is. Only for removing that
  /// organisation's listings, the one change its people may make while it is out.
  #[serde(default)]
  pub while_organisation_out: bool,
}

/// Input to the administration coordinator's `grant_counted_at` (ruling 61).
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CountedAtInput {
  pub grant: ActionHash,
  pub author: AgentPubKey,
  pub at: Timestamp,
  /// As [`CanInput::while_organisation_out`], for a removal written then.
  #[serde(default)]
  pub while_organisation_out: bool,
}

/// Input to the administration coordinator's `entity_accepted_then`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AcceptedAtInput {
  pub entity: String,
  pub hash: ActionHash,
  pub at: Timestamp,
}

/// Whether an act's author counted when they wrote it (ruling 61): asked of the
/// administration zome, from any coordinator.
pub fn author_counted_at(grant: &ActionHash, author: &AgentPubKey, at: Timestamp) -> ExternResult<bool> {
  crate::external_local_call(
    "grant_counted_at",
    "administration",
    CountedAtInput { grant: grant.clone(), author: author.clone(), at, while_organisation_out: false },
  )
}

/// The one field a catalogue reader needs of a revision: the grant it carries.
#[derive(Serialize, Deserialize, Debug, Clone, SerializedBytes)]
pub struct GrantOnly {
  #[serde(default)]
  pub grant: Option<ActionHash>,
}

/// The revision readers take as a catalogue item's latest (a service type, a medium of
/// exchange): of the revisions its update links point at, the newest by when it was
/// written whose author counted, on the grant it carries, just before writing it
/// (ruling 61); else the original. Validation lets an update link point only at a
/// revision of the same item, written by that revision's author, and a revision needs
/// an admin grant; it cannot see whether the grant still counted, so a revision written
/// by an administrator since removed or suspended is passed over here. A revision whose
/// grant has not arrived on this node yet does not count either, so until it does the
/// reader shows the revision before it (or the original).
pub fn latest_counted_revision(original: ActionHash, links: Vec<Link>) -> ExternResult<ActionHash> {
  let mut seen = std::collections::HashSet::new();
  let mut revisions = Vec::new();
  for link in links {
    let Some(hash) = link.target.into_action_hash() else { continue };
    if !seen.insert(hash.clone()) {
      continue;
    }
    let Some(record) = get(hash.clone(), GetOptions::default())? else { continue };
    if matches!(record.action().data, ActionData::Update(_)) {
      revisions.push((record.action().timestamp(), hash, record));
    }
  }
  revisions.sort_by_key(|(at, _, _)| std::cmp::Reverse(*at));
  for (at, hash, record) in revisions {
    let carried: Option<GrantOnly> = record.entry().to_app_option().ok().flatten();
    let Some(grant) = carried.and_then(|carried| carried.grant) else { continue };
    let just_before = Timestamp::from_micros(at.as_micros().saturating_sub(1));
    if author_counted_at(&grant, record.action().author(), just_before)? {
      return Ok(hash);
    }
  }
  Ok(original)
}

/// As [`author_counted_at`], for a removal of an organisation's listing: the
/// grant's organisation need not have been accepted then, its holder must.
pub fn author_counted_for_removal_at(grant: &ActionHash, author: &AgentPubKey, at: Timestamp) -> ExternResult<bool> {
  crate::external_local_call(
    "grant_counted_at",
    "administration",
    CountedAtInput { grant: grant.clone(), author: author.clone(), at, while_organisation_out: true },
  )
}

/// Whether an organisation is accepted now: not suspended (or its temporary
/// suspension has ended), closed or rejected.
pub fn organisation_accepted_now(organisation: &ActionHash) -> ExternResult<bool> {
  accepted_then("organizations", organisation, sys_time()?)
}

/// Input to the administration coordinator's `agent_accepted_then`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AgentAcceptedAtInput {
  pub agent: AgentPubKey,
  pub at: Timestamp,
}

/// Whether an agent's profile was accepted at `at`, from any coordinator.
pub fn agent_accepted_then(agent: &AgentPubKey, at: Timestamp) -> ExternResult<bool> {
  crate::external_local_call(
    "agent_accepted_then",
    "administration",
    AgentAcceptedAtInput { agent: agent.clone(), at },
  )
}

/// Whether an entity's status in effect at `at` was accepted, from any coordinator.
pub fn accepted_then(entity: &str, hash: &ActionHash, at: Timestamp) -> ExternResult<bool> {
  crate::external_local_call(
    "entity_accepted_then",
    "administration",
    AcceptedAtInput { entity: entity.to_string(), hash: hash.clone(), at },
  )
}

/// From another coordinator: the calling agent's grant for an ability, or none.
pub fn can_i(ability: Ability, scope: Option<ActionHash>) -> ExternResult<Option<ActionHash>> {
  external_local_call(
    "can",
    "administration",
    CanInput {
      agent: agent_info()?.agent_initial_pubkey,
      ability,
      scope,
      while_organisation_out: false,
    },
  )
}

/// As [`can_i`], counting a grant whose organisation is not accepted now. Only for
/// removing that organisation's listings (see [`CanInput::while_organisation_out`]).
pub fn can_i_to_remove(ability: Ability, scope: Option<ActionHash>) -> ExternResult<Option<ActionHash>> {
  external_local_call(
    "can",
    "administration",
    CanInput {
      agent: agent_info()?.agent_initial_pubkey,
      ability,
      scope,
      while_organisation_out: true,
    },
  )
}

/// From another coordinator: the calling agent's grant for an ability, or
/// `Unauthorized`.
pub fn require_grant(ability: Ability, scope: Option<ActionHash>) -> ExternResult<ActionHash> {
  can_i(ability, scope)?.ok_or_else(|| crate::errors::AdministrationError::Unauthorized.into())
}

#[cfg(test)]
mod tests {
  use super::*;

  fn org() -> Option<ActionHash> {
    Some(ActionHash::from_raw_36(vec![1; 36]))
  }

  #[test]
  fn the_steward_role_exists_only_with_the_stewarding_module() {
    assert!(!role_available(Role::Steward, false));
    assert!(role_available(Role::Steward, true));
    for role in [Role::Admin, Role::Member, Role::OrgCoordinator] {
      assert!(role_available(role, false));
      assert!(role_available(role, true));
    }
  }

  #[test]
  fn the_table_of_who_grants_what() {
    assert!(may_grant(Role::Admin, &None, Role::Admin, &None));
    assert!(may_grant(Role::Admin, &None, Role::Steward, &None));
    assert!(may_grant(Role::Admin, &None, Role::Member, &None));
    assert!(may_grant(Role::Admin, &None, Role::OrgCoordinator, &org()));
    assert!(!may_grant(Role::Steward, &None, Role::Admin, &None));
    assert!(may_grant(Role::Steward, &None, Role::Steward, &None));
    assert!(may_grant(Role::Steward, &None, Role::Member, &None));
    assert!(may_grant(Role::Steward, &None, Role::OrgCoordinator, &org()));
    assert!(may_grant(Role::OrgCoordinator, &org(), Role::OrgCoordinator, &org()));
    assert!(!may_grant(
      Role::OrgCoordinator,
      &org(),
      Role::OrgCoordinator,
      &Some(ActionHash::from_raw_36(vec![2; 36]))
    ));
    assert!(!may_grant(Role::OrgCoordinator, &org(), Role::Member, &None));
    assert!(!may_grant(Role::Member, &None, Role::Member, &None));
  }

  #[test]
  fn only_a_coordinator_of_the_organisation_may_dissolve_it() {
    let other = Some(ActionHash::from_raw_36(vec![2; 36]));
    assert!(grant_covers(Role::OrgCoordinator, &org(), &Ability::Dissolve, &org()));
    assert!(!grant_covers(Role::OrgCoordinator, &other, &Ability::Dissolve, &org()));
    for role in [Role::Admin, Role::Steward, Role::Member] {
      assert!(!grant_covers(role, &None, &Ability::Dissolve, &org()));
    }
  }

  #[test]
  fn a_coordinator_covers_their_organisation_only_and_an_admin_covers_all() {
    let other_org = Some(ActionHash::from_raw_36(vec![2; 36]));
    for ability in ORGANISATION_ABILITIES {
      assert!(grant_covers(Role::OrgCoordinator, &org(), &ability, &org()), "{ability:?}");
      assert!(!grant_covers(Role::OrgCoordinator, &org(), &ability, &other_org), "{ability:?}");
      assert!(grant_covers(Role::Admin, &None, &ability, &org()), "{ability:?}");
      assert!(!grant_covers(Role::Member, &None, &ability, &org()), "{ability:?}");
      assert!(grant_covers(Role::Steward, &None, &ability, &org()), "{ability:?}");
    }
    assert!(grant_covers(Role::Member, &None, &Ability::Participate, &None));
    assert!(!grant_covers(Role::Admin, &None, &Ability::Participate, &None));
    assert!(grant_covers(Role::Steward, &None, &Ability::ChangeStatus, &None));
  }

  /// The abilities `Coordinate` was split into (ruling 27).
  const ORGANISATION_ABILITIES: [Ability; 5] = [
    Ability::ManageOrganisation,
    Ability::AddMembers,
    Ability::RemoveMembers,
    Ability::PostForOrganisation,
    Ability::ManageListings,
  ];

  #[test]
  fn organisation_abilities_cascade_from_admin_through_steward_and_dissolve_stays_with_coordinators() {
    for ability in ORGANISATION_ABILITIES {
      assert_eq!(
        roles_for(&ability),
        vec![Role::OrgCoordinator, Role::Steward, Role::Admin],
        "{ability:?}"
      );
    }
    assert_eq!(roles_for(&Ability::Dissolve), vec![Role::OrgCoordinator]);
  }

  #[test]
  fn a_tag_carries_a_grant_there_and_back() {
    let hash = ActionHash::from_raw_36(vec![7; 36]);
    assert_eq!(grant_from_tag(&grant_tag(&hash)), Ok(hash));
    assert!(grant_from_tag(&LinkTag::new(vec![1, 2, 3])).is_err());
  }
}
