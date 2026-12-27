use email_address::EmailAddress;
use hdi::prelude::*;
use utils::{
  errors::{invalid, GrantValidationError, InvitationValidationError, OrganizationValidationError},
  grants::{
    chain_root, check_act, device_belongs_to, grant_from_tag, invitation_from_tag, load_invitation,
    Ability, Offer,
  },
  is_image,
};

#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Organization {
  /// The organisation's official name. It never changes once written (rulings 30,
  /// 58): validation cannot see an approval, so it is fixed from creation, and a
  /// proposal is renamed by withdrawing it and proposing again. After approval a new
  /// name is a new organisation.
  pub name: String,
  pub description: String,
  /// Also known as, or trading as (#107). Editable.
  #[serde(default)]
  pub also_known_as: Option<String>,
  pub logo: Option<SerializedBytes>,
  pub email: String,
  pub urls: Vec<String>,
  pub location: String,
  /// The grant an update rests on: a coordinator grant for this
  /// organisation, or an admin grant, held by the author. Absent on creation, and on an
  /// update by the organisation's creator while it has no coordinator: they may edit
  /// their proposal before it is approved and need no grant for it.
  #[serde(default)]
  pub grant: Option<ActionHash>,
}

/// The field rules, and, on an update, the role rule: the organisation's creator, or a
/// coordinator grant for this organisation, or an admin grant. The scope is the root of
/// the organisation's chain, which is the hash its coordinator grants name.
///
/// The creator passes at any time. The app lets them edit without a grant only while
/// the organisation has no coordinator, which validation cannot see (it reads no
/// links), so a creator since removed as coordinator, with a modified client, can
/// still write an edit that is valid. Stated in `validation.md`.
pub fn validate_organization_write(
  organization: Organization,
  author: &AgentPubKey,
  update_of: Option<&ActionHash>,
) -> ExternResult<ValidateCallbackResult> {
  let grant = organization.grant.clone();
  let name = organization.name.clone();
  let fields = validate_organization(organization)?;
  if fields != ValidateCallbackResult::Valid {
    return Ok(fields);
  }
  let Some(previous) = update_of else {
    return Ok(ValidateCallbackResult::Valid);
  };
  // Each revision keeps the name of the one it replaces, so every revision keeps the
  // name it was created with.
  let replaced: Option<Organization> = must_get_valid_record(previous.clone())?.entry().to_app_option().ok().flatten();
  if replaced.is_some_and(|r| r.name != name) {
    return invalid(OrganizationValidationError::NameChanged);
  }
  let (root, creator) = match chain_root(previous)? {
    Ok(found) => found,
    Err(reason) => return invalid(reason),
  };
  if &creator == author {
    return Ok(ValidateCallbackResult::Valid);
  }
  match check_act(&grant, author, &Ability::ManageOrganisation, &Some(root))? {
    Ok(_) => Ok(ValidateCallbackResult::Valid),
    Err(reason) => invalid(OrganizationValidationError::EditIsRoleAct(reason.to_string())),
  }
}

/// A membership link (`OrganizationMembers`, `OrganizationCoordinators`) runs from an
/// organisation to a user and carries, in its tag, the grant it rests on, held by the
/// link's author: a grant that carries `ability` for this organisation (AddMembers for a
/// member link, `Grant(OrgCoordinator)` for a coordinator link, both held by its
/// coordinators, by stewards and by administrators), or a network grant that may change a status (an
/// administrator's, or a steward's where the stewarding module is on).
///
/// The second is there for approval, which is when an approver writes the creator's
/// first two links. The rule cannot tell an approval from any other moment, so what it
/// enforces is wider than that: an administrator or a steward may write a membership
/// link for any organisation at any time. The coordinator zome only does so on approval.
/// Who is a coordinator for permission is the grant, not this link.
pub fn validate_create_link_organization_membership(
  link_author: &AgentPubKey,
  base_address: &AnyLinkableHash,
  target_address: &AnyLinkableHash,
  tag: &LinkTag,
  what: &str,
  ability: Ability,
) -> ExternResult<ValidateCallbackResult> {
  let Some(organization) = base_address.clone().into_action_hash() else {
    return invalid(OrganizationValidationError::MembershipLinkBase(what.to_string()));
  };
  if !matches!(crate::entry_at(base_address)?, Some((_, crate::EntryTypes::Organization(_)))) {
    return invalid(OrganizationValidationError::MembershipLinkBase(what.to_string()));
  }
  if !matches!(crate::entry_at(target_address)?, Some((_, crate::EntryTypes::User(_)))) {
    return invalid(OrganizationValidationError::MembershipLinkTarget(what.to_string()));
  }
  // A member accepting an invitation writes their own link, carrying the invitation
  // and their device proof (ruling 46).
  if ability == Ability::AddMembers {
    if let Ok((invitation, device)) = invitation_from_tag(tag) {
      return validate_accepted_membership(link_author, &organization, target_address, &invitation, &device);
    }
  }
  let grant = grant_from_tag(tag).ok();
  let as_coordinator = check_act(&grant, link_author, &ability, &Some(organization))?;
  if as_coordinator.is_ok() {
    return Ok(ValidateCallbackResult::Valid);
  }
  match check_act(&grant, link_author, &Ability::ChangeStatus, &None)? {
    Ok(_) => Ok(ValidateCallbackResult::Valid),
    Err(_) => invalid(OrganizationValidationError::MembershipIsRoleAct {
      what: what.to_string(),
      reason: as_coordinator.err().map(|r| r.to_string()).unwrap_or_default(),
    }),
  }
}

/// A member link written by the member, from an invitation to this organisation: the
/// invitation offers membership of it, names the person the link points at, and the
/// device proof shows the link's author is that person. A second device accepting the
/// same invitation writes a second link to the same person, which changes nothing a
/// reader sees, so it is not refused.
fn validate_accepted_membership(
  link_author: &AgentPubKey,
  organization: &ActionHash,
  target_address: &AnyLinkableHash,
  invitation_hash: &ActionHash,
  device: &ActionHash,
) -> ExternResult<ValidateCallbackResult> {
  let (invitation, _) = match load_invitation(invitation_hash)? {
    Ok(found) => found,
    Err(reason) => return invalid(reason),
  };
  let offered = Offer::Membership { organization: organization.clone() };
  if invitation.offer != offered || target_address != &AnyLinkableHash::from(invitation.invitee.clone()) {
    return invalid(InvitationValidationError::OffersSomethingElse);
  }
  match device_belongs_to(device, &invitation.invitee, link_author)? {
    Ok(()) => Ok(ValidateCallbackResult::Valid),
    Err(reason) => invalid(reason),
  }
}

/// The tag of an `OrganizationContacts` link: the ManageOrganisation grant its author
/// holds (39 bytes, as [`utils::grants::grant_tag`] writes one), then the contact's role
/// as text, which the interface shows.
pub fn contact_tag(grant: &ActionHash, role: &str) -> LinkTag {
  let mut bytes = grant.get_raw_39().to_vec();
  bytes.extend_from_slice(role.as_bytes());
  LinkTag::new(bytes)
}

/// The grant and the role text in an `OrganizationContacts` tag, as [`contact_tag`]
/// writes them. The grant is `Err` when the tag does not start with one.
pub fn contact_tag_parts(tag: &LinkTag) -> (Result<ActionHash, GrantValidationError>, &[u8]) {
  const GRANT_BYTES: usize = 39;
  if tag.0.len() < GRANT_BYTES {
    return (Err(GrantValidationError::TagCarriesNoGrant), &tag.0);
  }
  let (grant, role) = tag.0.split_at(GRANT_BYTES);
  match ActionHash::try_from_raw_39(grant.to_vec()) {
    Ok(hash) => (Ok(hash), role),
    Err(_) => (Err(GrantValidationError::TagCarriesNoGrant), &tag.0),
  }
}

pub fn validate_organization(organization: Organization) -> ExternResult<ValidateCallbackResult> {
  if organization.name.trim().is_empty() {
    return invalid(OrganizationValidationError::NameEmpty);
  }

  if let Some(bytes) = organization.logo {
    if !is_image(bytes) {
      return invalid(OrganizationValidationError::LogoInvalid);
    }
  }

  if !EmailAddress::is_valid(&organization.email) {
    return invalid(OrganizationValidationError::EmailInvalid);
  }

  Ok(ValidateCallbackResult::Valid)
}

pub fn validate_delete_organization(
  _action: Delete,
  _original_action: TypedAction<EntryCreationData>,
  _original_organization: Organization,
) -> ExternResult<ValidateCallbackResult> {
  Ok(ValidateCallbackResult::Valid)
}

/// An `OrganizationUpdates` link runs from an Organization's original record to an
/// update in its chain, and is written by that update's author
/// (`validate_update_link`).
pub fn validate_create_link_organization_updates(
  link_author: &AgentPubKey,
  base_address: &AnyLinkableHash,
  target_address: &AnyLinkableHash,
) -> ExternResult<ValidateCallbackResult> {
  crate::validate_update_link(
    link_author,
    base_address,
    target_address,
    |entry| matches!(entry, crate::EntryTypes::Organization(_)),
    "an OrganizationUpdates",
    "an Organization",
  )
}

pub fn validate_delete_link_organization_updates(
  _action: TypedAction<DeleteLinkData>,
  _original_action: TypedAction<CreateLinkData>,
  _base: AnyLinkableHash,
  _target: AnyLinkableHash,
  _tag: LinkTag,
) -> ExternResult<ValidateCallbackResult> {
  invalid(OrganizationValidationError::UpdatesLinkDeleteRefused)
}
