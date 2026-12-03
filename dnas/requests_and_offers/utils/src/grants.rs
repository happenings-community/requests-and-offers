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
  errors::{CommonError, GrantValidationError},
  dna_properties::FoundingQuorum,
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

/// `AdminList`'s position in `administration_integrity::EntryTypes` (spike for #616).
pub const ADMIN_LIST_ENTRY_INDEX: u8 = 3;

/// The integrity zome that registers `Organization`, and its position there, so an
/// organisation's claim is read only from a real organisation (spike for #616).
pub const USERS_ORGANIZATIONS_INTEGRITY_ZOME: &str = "users_organizations_integrity";
pub const ORGANIZATION_ENTRY_INDEX: u8 = 1;

/// The roles the chain of grants knows so far. Stored on the entry as a string, like
/// `Status.status_type`, so the schema does not change when a role is added.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
  /// Configures and runs the network. Granted by the progenitor key or an admin; on a
  /// network founded by a quorum of keys, seated by an admin list alone (spike for #616).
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
  /// Spike for #616: a seat. The holder writes it, citing an admin list that names them:
  /// the list is the invitation and this grant the acceptance. Validation checks that the
  /// list names the author and that its scope is the grant's; whether that list is still
  /// on the line, and whether a later list dropped the holder, is the read side's.
  /// Administrators on a founded network, and later an organisation's coordinators, are
  /// seated this way and no other.
  List(ActionHash),
}

/// Spike for #616: who holds a seat now, in one scope. The first list is signed by the
/// founders' quorum, each later one by a majority of the previous list's members, so a
/// removed administrator cannot write one alone. Validation cannot know a list has been
/// superseded: honest apps read the latest.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct AdminList {
  /// `None` for the network's administrators; an organisation's original action hash for
  /// its coordinators. Signed, and part of the content, so two scopes never share a list.
  pub scope: Option<ActionHash>,
  pub number: u32,
  pub members: Vec<AgentPubKey>,
  /// For each member of the previous list that this one drops, how far their chain had
  /// reached: their acts up to there, on that branch, stand.
  pub removed: Vec<CutOff>,
  pub previous: Option<ActionHash>,
  pub signatures: Vec<FounderSignature>,
}

/// Where a removed administrator's chain had reached when a list dropped them: a record of
/// theirs, by hash, at the position given.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CutOff {
  pub agent: AgentPubKey,
  pub seq: u32,
  pub action: ActionHash,
}

/// What each signer of an admin list signs: the list without its signatures, bound to this
/// network's DNA hash and to this purpose.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AdminListBody {
  pub dna_hash: DnaHash,
  pub purpose: String,
  pub scope: Option<ActionHash>,
  pub number: u32,
  pub members: Vec<AgentPubKey>,
  pub removed: Vec<CutOff>,
  pub previous: Option<ActionHash>,
}

/// The `purpose` every admin list signature carries.
pub const ADMIN_LIST_PURPOSE: &str = "requests-and-offers admin list";

impl AdminList {
  pub fn body(&self, dna_hash: DnaHash) -> AdminListBody {
    AdminListBody {
      dna_hash,
      purpose: ADMIN_LIST_PURPOSE.to_string(),
      scope: self.scope.clone(),
      number: self.number,
      members: self.members.clone(),
      removed: self.removed.clone(),
      previous: self.previous.clone(),
    }
  }
}

/// The most administrators one list names, so that a majority always fits a `u8`.
pub const MAX_LIST_MEMBERS: usize = 255;

/// A majority of `n` signers: more than half. Lists hold at most [`MAX_LIST_MEMBERS`].
pub fn majority(n: usize) -> u8 {
  (n.min(MAX_LIST_MEMBERS) / 2 + 1) as u8
}

/// The fixed base the network's first admin lists are linked from.
pub const ADMIN_LISTS_ANCHOR: [u8; 32] = *b"requests-and-offers admin lists.";

pub fn admin_lists_anchor() -> ExternalHash {
  ExternalHash::from_raw_32(ADMIN_LISTS_ANCHOR.to_vec())
}

/// Where the first lists of a scope are indexed: the network's under the fixed anchor, an
/// organisation's under the organisation itself. Later lists are indexed under the
/// content of the list they follow, which carries the scope.
pub fn first_lists_base(scope: &Option<ActionHash>) -> AnyLinkableHash {
  match scope {
    None => admin_lists_anchor().into(),
    Some(organization) => organization.clone().into(),
  }
}

/// The role a list of this scope seats: administrators for the network, coordinators for
/// an organisation.
pub fn list_role(scope: &Option<ActionHash>) -> Role {
  match scope {
    None => Role::Admin,
    Some(_) => Role::OrgCoordinator,
  }
}

/// One key's signature over an [`AdminListBody`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FounderSignature {
  pub key: AgentPubKey,
  pub signature: Signature,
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
  /// Edit an organisation and its membership. The scope names it.
  Coordinate,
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
    Ability::Coordinate => vec![Role::OrgCoordinator, Role::Admin],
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

/// The index of an integrity zome in this DNA.
fn zome_index_of(zome: &str) -> ExternResult<ZomeIndex> {
  let names = dna_info()?.zome_names;
  let position = names
    .iter()
    .position(|name| name.0.as_ref() == zome)
    .ok_or_else(|| {
      CommonError::InvalidData(format!("{zome} is not an integrity zome of this DNA"))
    })?;
  Ok(ZomeIndex(position as u8))
}

/// Whether an action created an entry of the given type in the given integrity zome.
fn is_entry_of(action: &Action, zome: &str, entry_index: u8) -> ExternResult<bool> {
  let Some(EntryType::App(def)) = action.entry_type() else {
    return Ok(false);
  };
  Ok(def.zome_index == zome_index_of(zome)? && def.entry_index == EntryDefIndex(entry_index))
}

/// Whether an action created an entry of the given type in the administration
/// integrity zome.
fn is_administration_entry(action: &Action, entry_index: u8) -> ExternResult<bool> {
  is_entry_of(action, ADMINISTRATION_INTEGRITY_ZOME, entry_index)
}

/// The founding fields of an organisation's claim. Decoded from the `Organization` entry,
/// whose other fields are ignored; the entry type is checked before this is trusted.
#[derive(Serialize, Deserialize, SerializedBytes, Debug, Clone)]
struct OrganizationClaim {
  #[serde(default)]
  founding_keys: Option<Vec<AgentPubKey>>,
  #[serde(default)]
  founding_quorum: Option<u8>,
}

/// An organisation's founding quorum, from its claim (spike for #616): the create that
/// began the organisation, whose hash is the scope of its lists and grants. Never read
/// from a later revision: an update cannot change these fields, and reading the create
/// alone means no revision is ever consulted. `Ok(Ok(None))` for an organisation that
/// carries no founding keys.
pub fn organization_founding(
  organization: &ActionHash,
) -> ExternResult<Result<Option<FoundingQuorum>, GrantValidationError>> {
  let record = must_get_valid_record(organization.clone())?;
  if !matches!(record.action().data, ActionData::Create(_))
    || !is_entry_of(record.action(), USERS_ORGANIZATIONS_INTEGRITY_ZOME, ORGANIZATION_ENTRY_INDEX)?
  {
    return Ok(Err(GrantValidationError::ScopeNotAnOrganization));
  }
  let claim: OrganizationClaim = match record.entry().to_app_option() {
    Ok(Some(claim)) => claim,
    _ => return Ok(Err(GrantValidationError::ScopeNotAnOrganization)),
  };
  match (claim.founding_keys, claim.founding_quorum) {
    (None, None) => Ok(Ok(None)),
    (Some(keys), Some(quorum)) => match FoundingQuorum::checked(keys, quorum) {
      Ok(founding) => Ok(Ok(Some(founding))),
      Err(reason) => Ok(Err(GrantValidationError::OrganizationFounding(reason))),
    },
    _ => Ok(Err(GrantValidationError::OrganizationFounding(
      "founding_keys and founding_quorum are set together or not at all".to_string(),
    ))),
  }
}

/// The founding quorum whose signatures carry a scope's lists (spike for #616): the
/// network's, from its properties, for `None`; an organisation's, from its claim. An
/// organisation's lists exist only on a founded network: on an unfounded one (development,
/// tests) its coordinators are seated by grants, as before lists, whatever its claim says.
pub fn founding_for(
  scope: &Option<ActionHash>,
) -> ExternResult<Result<Option<FoundingQuorum>, GrantValidationError>> {
  let network = DnaProperties::get_founding_quorum()?;
  match scope {
    None => Ok(Ok(network)),
    Some(_) if network.is_none() => Ok(Ok(None)),
    Some(organization) => organization_founding(organization),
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

/// A valid `AdminList` and the agent who wrote it, or `None` when the record is anything
/// else. By entry type, as for [`load_revocation`].
pub fn load_admin_list(hash: &ActionHash) -> ExternResult<Option<(AdminList, AgentPubKey)>> {
  Ok(load_admin_list_record(hash)?.map(|(list, author, _)| (list, author)))
}

/// An admin list, its author and its entry hash, if the record holds one.
pub fn load_admin_list_record(
  hash: &ActionHash,
) -> ExternResult<Option<(AdminList, AgentPubKey, EntryHash)>> {
  let record = must_get_valid_record(hash.clone())?;
  if !is_administration_entry(record.action(), ADMIN_LIST_ENTRY_INDEX)? {
    return Ok(None);
  }
  let Some(entry) = record.action().entry_hash().cloned() else {
    return Ok(None);
  };
  match record.entry().to_app_option::<AdminList>() {
    Ok(Some(list)) => Ok(Some((list, record.action().author().clone(), entry))),
    _ => Ok(None),
  }
}

/// What an admin list says, apart from who signed it and which copy of the list before it
/// it names: its number, its members and its cut-offs, each set in one order. Two lists
/// with the same content are the same list.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct AdminListContent {
  pub scope: Option<ActionHash>,
  pub number: u32,
  pub members: Vec<AgentPubKey>,
  pub removed: Vec<CutOff>,
}

impl AdminList {
  /// The hash of this list's content (see [`AdminListContent`]).
  pub fn content(&self) -> ExternResult<EntryHash> {
    let mut members = self.members.clone();
    members.sort();
    let mut removed = self.removed.clone();
    removed.sort_by(|a, b| a.agent.cmp(&b.agent));
    hash_entry(AdminListContent {
      scope: self.scope.clone(),
      number: self.number,
      members,
      removed,
    })
  }
}

/// Whether the founders' quorum signed this list: that many founding keys each signed its
/// body validly. One function for validation and the coordinator, so the flag a link
/// carries is the flag validation expects.
pub fn founders_signed_list(
  list: &AdminList,
  founding: &crate::dna_properties::FoundingQuorum,
  dna_hash: DnaHash,
) -> ExternResult<bool> {
  let body = list.body(dna_hash);
  let mut signed: Vec<&AgentPubKey> = Vec::new();
  for signature in &list.signatures {
    if founding.keys.contains(&signature.key)
      && !signed.contains(&&signature.key)
      && verify_signature(signature.key.clone(), signature.signature.clone(), &body)?
    {
      signed.push(&signature.key);
    }
  }
  Ok(signed.len() >= founding.quorum as usize)
}

/// The parts of an admin list link's tag, each checked by validation.
#[derive(Debug, Clone, PartialEq)]
pub struct AdminListTag {
  /// The founders' quorum signed the list.
  pub by_founders: bool,
  /// The list's entry: copies with the same signatures share it.
  pub entry: EntryHash,
  /// The list's content: copies with any signatures share it.
  pub content: EntryHash,
}

/// The tag on a link to an admin list, so a reader can group copies of a list, and find
/// the side the founders signed, without fetching each record.
pub fn admin_list_tag(tag: &AdminListTag) -> LinkTag {
  let mut bytes = vec![u8::from(tag.by_founders)];
  bytes.extend_from_slice(tag.entry.get_raw_39());
  bytes.extend_from_slice(tag.content.get_raw_39());
  LinkTag::new(bytes)
}

pub fn parse_admin_list_tag(tag: &LinkTag) -> Option<AdminListTag> {
  let (flag, rest) = tag.0.split_first()?;
  let by_founders = match flag {
    0 => false,
    1 => true,
    _ => return None,
  };
  if rest.len() != 78 {
    return None;
  }
  let (entry, content) = rest.split_at(39);
  Some(AdminListTag {
    by_founders,
    entry: EntryHash::try_from_raw_39(entry.to_vec()).ok()?,
    content: EntryHash::try_from_raw_39(content.to_vec()).ok()?,
  })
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

/// `check_act` for `Coordinate` on an organisation (ruling 20, 2 December). On an
/// organisation with lists, only a coordinator seat for it covers the act: an
/// administrator moderates such an organisation (status) and does not coordinate it.
/// An organisation that wants an administrator's help names them on its next list.
/// On an organisation without lists (an unfounded network), an administrator's grant
/// still covers it, as before.
pub fn check_coordinate(
  grant: &Option<ActionHash>,
  author: &AgentPubKey,
  organization: &ActionHash,
) -> ExternResult<Result<ActionHash, GrantValidationError>> {
  let hash = match check_act(grant, author, &Ability::Coordinate, &Some(organization.clone()))? {
    Ok(hash) => hash,
    Err(reason) => return Ok(Err(reason)),
  };
  match founding_for(&Some(organization.clone()))? {
    Ok(None) => return Ok(Ok(hash)),
    Ok(Some(_)) => {}
    Err(reason) => return Ok(Err(reason)),
  }
  let (seat, _) = match load_grant(&hash)? {
    Ok(found) => found,
    Err(reason) => return Ok(Err(reason)),
  };
  match seat.parsed_role() {
    Ok(Role::OrgCoordinator) => Ok(Ok(hash)),
    Ok(_) => Ok(Err(GrantValidationError::AdminModeratesListedOrganization)),
    Err(reason) => Ok(Err(reason)),
  }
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

/// An accepted-index link's tag (spike for #616): the accepting grant, then, for an
/// organisation, the record the acceptance approved. Readers show that record as the
/// organisation's last edit made without a grant: after acceptance, its creator edits
/// only through a seat on its lists (Sam, 3 December).
pub fn accepted_tag(grant: &ActionHash, approved: Option<&ActionHash>) -> LinkTag {
  let mut bytes = grant.get_raw_39().to_vec();
  if let Some(approved) = approved {
    bytes.extend_from_slice(approved.get_raw_39());
  }
  LinkTag::new(bytes)
}

/// The grant and, if there is one, the approved record an accepted-index tag carries.
pub fn accepted_from_tag(
  tag: &LinkTag,
) -> Result<(ActionHash, Option<ActionHash>), GrantValidationError> {
  let bytes = &tag.0;
  let hash = |part: &[u8]| {
    ActionHash::try_from_raw_39(part.to_vec()).map_err(|_| GrantValidationError::TagCarriesNoGrant)
  };
  match bytes.len() {
    39 => Ok((hash(bytes)?, None)),
    78 => Ok((hash(&bytes[..39])?, Some(hash(&bytes[39..])?))),
    _ => Err(GrantValidationError::TagCarriesNoGrant),
  }
}

/// Whether an organisation counts as accepted, and the records its standing acceptances
/// approved (spike for #616).
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct OrganizationAcceptance {
  pub accepted: bool,
  pub approved: Vec<ActionHash>,
}

/// Input to the administration coordinator's `organization_edit_stands`: an edit of an
/// organisation with lists, its author, and the grant it rests on.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct OrganizationEditInput {
  pub organization: ActionHash,
  pub edit: ActionHash,
  pub author: AgentPubKey,
  pub grant: ActionHash,
}

/// Input to the administration coordinator's `revoke_roles_of`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct RevokeRolesOfInput {
  pub holder: AgentPubKey,
  pub role: Role,
  pub scope: Option<ActionHash>,
  pub reason: String,
}

/// Input to the administration coordinator's `grant_role`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct GrantRoleInput {
  pub role: Role,
  pub holder: AgentPubKey,
  pub scope: Option<ActionHash>,
}

/// Input to the administration coordinator's `can`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CanInput {
  pub agent: AgentPubKey,
  pub ability: Ability,
  pub scope: Option<ActionHash>,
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
    assert!(grant_covers(Role::OrgCoordinator, &org(), &Ability::Coordinate, &org()));
    assert!(!grant_covers(
      Role::OrgCoordinator,
      &org(),
      &Ability::Coordinate,
      &Some(ActionHash::from_raw_36(vec![2; 36]))
    ));
    assert!(grant_covers(Role::Admin, &None, &Ability::Coordinate, &org()));
    assert!(!grant_covers(Role::Member, &None, &Ability::Coordinate, &org()));
    assert!(grant_covers(Role::Member, &None, &Ability::Participate, &None));
    assert!(!grant_covers(Role::Admin, &None, &Ability::Participate, &None));
    assert!(grant_covers(Role::Steward, &None, &Ability::ChangeStatus, &None));
  }

  #[test]
  fn a_tag_carries_a_grant_there_and_back() {
    let hash = ActionHash::from_raw_36(vec![7; 36]);
    assert_eq!(grant_from_tag(&grant_tag(&hash)), Ok(hash));
    assert!(grant_from_tag(&LinkTag::new(vec![1, 2, 3])).is_err());
  }
}

#[cfg(test)]
mod majority_tests {
  use super::{admin_list_tag, majority, parse_admin_list_tag, AdminListTag};
  use hdk::prelude::*;

  /// An admin list link's tag reads back as written, and a tag of the wrong length or
  /// with an unknown flag reads as nothing.
  #[test]
  fn an_admin_list_tag_reads_back() {
    let tag = AdminListTag {
      by_founders: true,
      entry: EntryHash::from_raw_36(vec![1; 36]),
      content: EntryHash::from_raw_36(vec![2; 36]),
    };
    let written = admin_list_tag(&tag);
    assert_eq!(parse_admin_list_tag(&written), Some(tag));
    let mut flag = written.0.clone();
    flag[0] = 2;
    assert_eq!(parse_admin_list_tag(&LinkTag::new(flag)), None);
    assert_eq!(parse_admin_list_tag(&LinkTag::new(written.0[..40].to_vec())), None);
  }

  /// More than half: one alone decides only a list of one; two of two; two of three.
  /// Taking `n / 2` instead (half, not more) fails the even rows.
  #[test]
  fn a_majority_is_more_than_half() {
    assert_eq!(majority(1), 1);
    assert_eq!(majority(2), 2);
    assert_eq!(majority(3), 2);
    assert_eq!(majority(4), 3);
    assert_eq!(majority(5), 3);
  }
}
