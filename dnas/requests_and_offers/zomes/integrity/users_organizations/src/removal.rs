//! Removing someone from an organisation (stewarding step 2, ruling 47).
//!
//! An organisation's member, coordinator and contact links are never
//! tombstoned: a tombstone carries no tag, so it cannot cite a grant, and one
//! written by anyone would make a member vanish for every reader. A removal
//! is a record instead. It names the exact link, and either the remover's
//! grant or, for leaving, the leaver's device proof. Readers count a link as
//! gone when an `OrganizationRemovals` link from the organisation leads to a
//! removal naming it. Someone removed and invited back gets a new link, which
//! counts again.
//!
//! The last-coordinator and last-administrator guards stay in the coordinator
//! zomes: validation cannot count holders, which are links and grants.

use crate::LinkTypes;
use hdi::prelude::*;
use utils::{
  errors::{invalid, OrganizationValidationError},
  grants::{check_act, device_belongs_to, Ability, Role},
};

/// The longest reason a removal may carry, in bytes.
pub const MAX_REMOVAL_REASON_BYTES: usize = 500;

#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Removal {
  /// The `OrganizationMembers`, `OrganizationCoordinators` or
  /// `OrganizationContacts` link removed: its create action.
  pub link: ActionHash,
  /// The remover's grant: RemoveMembers for a member, `Grant(OrgCoordinator)`
  /// for a coordinator, ManageOrganisation for a contact. Absent when leaving.
  pub grant: Option<ActionHash>,
  /// When leaving: the `UserAgents` link from the person the link points at to
  /// the author, which proves the link is the author's own.
  pub device: Option<ActionHash>,
  pub reason: Option<String>,
}

/// Which of the three links a removal names, and the organisation and person.
pub struct Removed {
  pub organization: ActionHash,
  pub person: ActionHash,
  pub ability: Ability,
}

/// The link a removal names, read as one of the three membership links of this
/// zome, or `None` when it is anything else.
pub fn removed_link(link: &ActionHash) -> ExternResult<Option<Removed>> {
  let record = must_get_valid_record(link.clone())?;
  let ActionData::CreateLink(create) = &record.action().data else {
    return Ok(None);
  };
  if create.zome_index != zome_info()?.id {
    return Ok(None);
  }
  let ability = match LinkTypes::try_from(ScopedLinkType {
    zome_index: create.zome_index,
    zome_type: create.link_type,
  }) {
    Ok(crate::LinkTypes::OrganizationMembers) => Ability::RemoveMembers,
    Ok(crate::LinkTypes::OrganizationCoordinators) => Ability::Grant(Role::OrgCoordinator),
    Ok(crate::LinkTypes::OrganizationContacts) => Ability::ManageOrganisation,
    _ => return Ok(None),
  };
  let (Some(organization), Some(person)) = (
    create.base_address.clone().into_action_hash(),
    create.target_address.clone().into_action_hash(),
  ) else {
    return Ok(None);
  };
  Ok(Some(Removed {
    organization,
    person,
    ability,
  }))
}


/// A removal is valid when it names one of the three links, its reason is
/// bounded, and either its author holds a grant that covers removing that link
/// for that organisation, or it is leaving: no grant, and a device proof that
/// the person the link points at is the author.
pub fn validate_removal(author: &AgentPubKey, removal: &Removal) -> ExternResult<ValidateCallbackResult> {
  if removal.reason.as_ref().is_some_and(|r| r.len() > MAX_REMOVAL_REASON_BYTES) {
    return invalid(OrganizationValidationError::RemovalReasonTooLong(MAX_REMOVAL_REASON_BYTES));
  }
  let Some(removed) = removed_link(&removal.link)? else {
    return invalid(OrganizationValidationError::RemovalNotOfMembership);
  };
  if removal.grant.is_none() {
    let Some(device) = &removal.device else {
      return invalid(OrganizationValidationError::LeavingNotYourOwn);
    };
    return match device_belongs_to(device, &removed.person, author)? {
      Ok(()) => Ok(ValidateCallbackResult::Valid),
      Err(_) => invalid(OrganizationValidationError::LeavingNotYourOwn),
    };
  }
  match check_act(&removal.grant, author, &removed.ability, &Some(removed.organization))? {
    Ok(_) => Ok(ValidateCallbackResult::Valid),
    Err(reason) => invalid(OrganizationValidationError::RemovalIsRoleAct(reason.to_string())),
  }
}

/// `OrganizationRemovals`: from an organisation to a removal of one of its
/// links, written by the removal's author, so a reader that follows it reaches
/// only valid removals of that organisation's links.
pub fn validate_create_link_organization_removals(
  link_author: &AgentPubKey,
  base_address: &AnyLinkableHash,
  target_address: &AnyLinkableHash,
) -> ExternResult<ValidateCallbackResult> {
  let Some(target) = target_address.clone().into_action_hash() else {
    return invalid(OrganizationValidationError::RemovalLinkMismatch);
  };
  let Some((record, crate::EntryTypes::Removal(removal))) = crate::entry_at(&target.clone().into())? else {
    return invalid(OrganizationValidationError::RemovalLinkMismatch);
  };
  if record.action().author() != link_author {
    return invalid(OrganizationValidationError::RemovalLinkMismatch);
  }
  match removed_link(&removal.link)? {
    Some(removed) if base_address == &AnyLinkableHash::from(removed.organization.clone()) => {
      Ok(ValidateCallbackResult::Valid)
    }
    _ => invalid(OrganizationValidationError::RemovalLinkMismatch),
  }
}
