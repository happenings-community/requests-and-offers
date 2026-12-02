use email_address::EmailAddress;
use hdi::prelude::*;
use utils::{
  dna_properties::FoundingQuorum,
  errors::{invalid, OrganizationValidationError},
  grants::{chain_root, check_act, check_coordinate, founding_for, grant_from_tag, Ability},
  is_image, DnaProperties,
};

#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Organization {
  pub name: String,
  pub description: String,
  pub full_legal_name: String,
  pub logo: Option<SerializedBytes>,
  pub email: String,
  pub urls: Vec<String>,
  pub location: String,
  /// The grant an update rests on: a coordinator grant for this
  /// organisation, or an admin grant where the organisation has no lists (ruling 20),
  /// held by the author. Absent on creation, and on an
  /// update by the organisation's creator while it has no coordinator: they may edit
  /// their proposal before it is approved and need no grant for it.
  #[serde(default)]
  pub grant: Option<ActionHash>,
  /// Spike for #616: the organisation's claim. The keys whose quorum signs its first list
  /// of coordinators and settles a fork in its lists; one of one for an organisation run
  /// by one person, which it declares. Set when the organisation is created, never
  /// changed, and required on a network founded by a quorum of keys. The keys are made
  /// for this organisation and are not its creator's own key, so they can be handed on.
  #[serde(default)]
  pub founding_keys: Option<Vec<AgentPubKey>>,
  #[serde(default)]
  pub founding_quorum: Option<u8>,
}

/// The field rules, and, on an update, the role rule: the organisation's creator, or a
/// coordinator grant for this organisation, or an admin grant where the organisation has
/// no lists (`check_coordinate`). The scope is the root of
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
  let claim = (organization.founding_keys.clone(), organization.founding_quorum);
  let fields = validate_organization(organization)?;
  if fields != ValidateCallbackResult::Valid {
    return Ok(fields);
  }
  let Some(previous) = update_of else {
    return validate_claim(&claim, author);
  };
  let (root, creator) = match chain_root(previous)? {
    Ok(found) => found,
    Err(reason) => return invalid(reason),
  };
  // The claim is fixed: an update carries the founding keys and quorum the create did.
  let original: Organization = match must_get_valid_record(root.clone())?.entry().to_app_option() {
    Ok(Some(original)) => original,
    _ => return invalid(OrganizationValidationError::FoundingKeysFixed),
  };
  if (original.founding_keys, original.founding_quorum) != claim {
    return invalid(OrganizationValidationError::FoundingKeysFixed);
  }
  if &creator == author {
    return Ok(ValidateCallbackResult::Valid);
  }
  match check_coordinate(&grant, author, &root)? {
    Ok(_) => Ok(ValidateCallbackResult::Valid),
    Err(reason) => invalid(OrganizationValidationError::EditIsRoleAct(reason.to_string())),
  }
}

/// An organisation's claim, as created (spike for #616): on a founded network it carries
/// founding keys and a quorum; where it does, they are distinct, the quorum is more than
/// half of them (one of one for a single operator), and none is the creator's own key.
fn validate_claim(
  claim: &(Option<Vec<AgentPubKey>>, Option<u8>),
  author: &AgentPubKey,
) -> ExternResult<ValidateCallbackResult> {
  match claim {
    (None, None) => {
      if DnaProperties::get_founding_quorum()?.is_some() {
        return invalid(OrganizationValidationError::ClaimNeedsFoundingKeys);
      }
      Ok(ValidateCallbackResult::Valid)
    }
    (Some(keys), Some(quorum)) => {
      if let Err(reason) = FoundingQuorum::checked(keys.clone(), *quorum) {
        return invalid(OrganizationValidationError::ClaimFounding(reason));
      }
      if keys.contains(author) {
        return invalid(OrganizationValidationError::FoundingKeyIsCreator);
      }
      Ok(ValidateCallbackResult::Valid)
    }
    _ => invalid(OrganizationValidationError::ClaimFounding(
      "founding_keys and founding_quorum are set together or not at all".to_string(),
    )),
  }
}

/// A membership link (`OrganizationMembers`, `OrganizationCoordinators`) runs from an
/// organisation to a user and carries, in its tag, the grant it rests on, held by the
/// link's author: a coordinator grant for this organisation, or a network grant that may
/// change a status (an administrator's, or a steward's where the stewarding module is on).
/// On an organisation with lists, only the first (ruling 20): administrators moderate it
/// and do not change its people, and its approval writes no membership links.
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
  let grant = grant_from_tag(tag).ok();
  let as_coordinator = check_coordinate(&grant, link_author, &organization)?;
  if as_coordinator.is_ok() {
    return Ok(ValidateCallbackResult::Valid);
  }
  // An organisation with lists: its own coordinators only (ruling 20). Approval writes no
  // membership links for it, so the status route below is not needed.
  match founding_for(&Some(organization.clone()))? {
    Ok(None) => {}
    Ok(Some(_)) => {
      return invalid(OrganizationValidationError::MembershipIsRoleAct {
        what: what.to_string(),
        reason: as_coordinator.err().map(|r| r.to_string()).unwrap_or_default(),
      })
    }
    Err(reason) => return invalid(reason),
  }
  match check_act(&grant, link_author, &Ability::ChangeStatus, &None)? {
    Ok(_) => Ok(ValidateCallbackResult::Valid),
    Err(_) => invalid(OrganizationValidationError::MembershipIsRoleAct {
      what: what.to_string(),
      reason: as_coordinator.err().map(|r| r.to_string()).unwrap_or_default(),
    }),
  }
}

pub fn validate_organization(organization: Organization) -> ExternResult<ValidateCallbackResult> {
  if organization.full_legal_name.trim().is_empty() {
    return invalid(OrganizationValidationError::LegalNameEmpty);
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
