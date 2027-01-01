//! Link rules (#234) for the link types the grants stack does not already
//! route: every one gets a shape, a writer and a tombstone rule, from the
//! parts in `utils::links`. `OrganizationMembers`, `OrganizationCoordinators`,
//! `UserUpdates` and `OrganizationUpdates` keep their own rules in `lib.rs`.

use utils::errors::{invalid, LinkProblem, OrganizationValidationError};
use utils::grants::{check_act, Ability};
use hdi::prelude::*;
use utils::links::{
  check_create, check_delete, check_end, verdict, End, Spec, Tombstone, Writer, ORGANIZATION, STATUS, USER,
};

use crate::LinkTypes;

/// The longest contact role, in bytes. The role is text the coordinator types.
pub const MAX_CONTACT_ROLE_BYTES: usize = 100;

/// The rule for each link type this module routes.
fn spec(link_type: &LinkTypes) -> Option<Spec> {
  Some(match link_type {
    // Written once, by the user, about themselves, when they register.
    // Never tombstoned.
    LinkTypes::MyUser => Spec {
      name: "MyUser",
      base: End::Agent,
      target: End::Record(&[USER]),
      writer: Writer::AuthorOfBoth,
      tombstone: Tombstone::Never,
    },
    LinkTypes::UserAgents => Spec {
      name: "UserAgents",
      base: End::Record(&[USER]),
      target: End::Agent,
      writer: Writer::AuthorOfBoth,
      tombstone: Tombstone::Never,
    },
    LinkTypes::AllUsers => Spec {
      name: "AllUsers",
      base: End::Path(&["users"]),
      target: End::Record(&[USER]),
      writer: Writer::AuthorOfTarget,
      tombstone: Tombstone::Never,
    },
    LinkTypes::UserStatus => Spec {
      name: "UserStatus",
      base: End::Record(&[USER]),
      target: End::Record(&[STATUS]),
      writer: Writer::AuthorOfBoth,
      tombstone: Tombstone::Never,
    },
    // Written by an organisation's creator for themselves, and by a
    // coordinator or administrator for a new member, with no grant in the
    // tag. Never tombstoned (#234): a membership ends with a removal record
    // (ruling 47) and a proposal by being withdrawn, and readers leave both out.
    LinkTypes::UserOrganizations => Spec {
      name: "UserOrganizations",
      base: End::Record(&[USER]),
      target: End::Record(&[ORGANIZATION]),
      writer: Writer::Open,
      tombstone: Tombstone::Never,
    },
    // Written by the creator. Never tombstoned (#234): a withdrawn
    // organisation's deleted record withdraws it, and readers leave it out.
    LinkTypes::AllOrganizations => Spec {
      name: "AllOrganizations",
      base: End::Path(&["organizations"]),
      target: End::Record(&[ORGANIZATION]),
      writer: Writer::AuthorOfTarget,
      tombstone: Tombstone::Never,
    },
    // Never tombstoned: an organisation's status is read from its records.
    LinkTypes::OrganizationStatus => Spec {
      name: "OrganizationStatus",
      base: End::Record(&[ORGANIZATION]),
      target: End::Record(&[STATUS]),
      writer: Writer::AuthorOfBoth,
      tombstone: Tombstone::Never,
    },
    _ => return None,
  })
}

/// `OrganizationContacts` names an organisation's contact person. Its tag carries
/// the ManageOrganisation grant its author holds for that organisation (a
/// coordinator's, a steward's or an administrator's), then the contact's role as text, which
/// the interface reads back ([`crate::contact_tag`]).
///
/// That the contact is one of the organisation's coordinators (ruling 28) is
/// checked by the coordinator zome: validation reads no links. The link is never
/// tombstoned: a `Removal` record citing a grant, or the leaver's device proof,
/// ends it (stewarding step 2).
fn validate_contact_link(
  author: &AgentPubKey,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
  tag: &LinkTag,
) -> ExternResult<ValidateCallbackResult> {
  let name = "OrganizationContacts";
  let organization = match check_end(base, &End::Record(&[ORGANIZATION]), "base")? {
    Ok(_) => base.clone().into_action_hash(),
    Err(reason) => return Ok(verdict(Err(reason), name)),
  };
  if let Err(reason) = check_end(target, &End::Record(&[USER]), "target")? {
    return Ok(verdict(Err(reason), name));
  }
  let (grant, role) = crate::contact_tag_parts(tag);
  if let Err(reason) = check_contact_role(role) {
    return Ok(verdict(Err(reason), name));
  }
  match check_act(&grant.ok(), author, &Ability::ManageOrganisation, &organization)? {
    Ok(_) => Ok(ValidateCallbackResult::Valid),
    Err(reason) => invalid(OrganizationValidationError::ContactIsRoleAct(reason.to_string())),
  }
}

/// The contact role: UTF-8 text, from one byte to [`MAX_CONTACT_ROLE_BYTES`].
pub fn check_contact_role(role: &[u8]) -> Result<(), LinkProblem> {
  if role.is_empty() || role.len() > MAX_CONTACT_ROLE_BYTES {
    return Err(LinkProblem::ContactRoleLength(MAX_CONTACT_ROLE_BYTES));
  }
  std::str::from_utf8(role)
    .map(|_| ())
    .map_err(|_| LinkProblem::ContactRoleNotText)
}

/// Routes a create for a type this module covers. `None` for the four types
/// `lib.rs` routes itself.
pub fn validate_create_link(
  link_type: &LinkTypes,
  author: &AgentPubKey,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
  tag: &LinkTag,
) -> ExternResult<ValidateCallbackResult> {
  if matches!(link_type, LinkTypes::OrganizationContacts) {
    return validate_contact_link(author, base, target, tag);
  }
  match spec(link_type) {
    Some(spec) => check_create(&spec, author, base, target, tag),
    None => Ok(ValidateCallbackResult::Valid),
  }
}

pub fn validate_delete_link(
  link_type: &LinkTypes,
  link_author: &AgentPubKey,
  author: &AgentPubKey,
) -> ValidateCallbackResult {
  match spec(link_type) {
    Some(spec) => check_delete(spec.name, spec.tombstone, link_author, author),
    // `OrganizationContacts`, and the types the grants stack routes in
    // `lib.rs`, whose own arms come first.
    None => ValidateCallbackResult::Valid,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_contact_role_is_bounded_text() {
    assert_eq!(check_contact_role(b"Treasurer"), Ok(()));
    assert!(check_contact_role(b"").is_err());
    assert!(check_contact_role(&[b'a'; MAX_CONTACT_ROLE_BYTES + 1]).is_err());
    assert!(check_contact_role(&[0xff, 0xfe]).is_err());
  }

  /// Invitations prove a device by its `UserAgents` link, found by this index.
  #[test]
  fn user_agents_is_at_the_index_invitations_read() {
    assert_eq!(crate::LinkTypes::UserAgents as u8, utils::grants::USER_AGENTS_LINK_INDEX);
  }

  /// Status validation recognises a person's profile by this index.
  #[test]
  fn user_is_at_the_index_status_validation_reads() {
    assert_eq!(crate::UnitEntryTypes::User as u8, utils::grants::USER_ENTRY_INDEX);
  }

  #[test]
  fn a_contact_tag_carries_a_grant_then_the_role() {
    let grant = ActionHash::from_raw_36(vec![7; 36]);
    let tag = crate::contact_tag(&grant, "Treasurer");
    let (found, role) = crate::contact_tag_parts(&tag);
    assert_eq!(found, Ok(grant));
    assert_eq!(role, b"Treasurer");
    // A role alone, as dev wrote it, carries no grant.
    let bare = LinkTag::new(b"Treasurer".to_vec());
    let (found, role) = crate::contact_tag_parts(&bare);
    assert!(found.is_err());
    assert_eq!(role, b"Treasurer");
  }
}
