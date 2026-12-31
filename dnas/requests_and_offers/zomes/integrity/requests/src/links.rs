//! Link rules (#234). Every link type has a shape, a writer and a tombstone
//! rule; `utils::links` holds the parts. What stays open until #234 phase 2,
//! and why, is stated beside each type.

use hdi::prelude::*;
use utils::links::{
  check_create, check_delete, unused, End, Spec, Tombstone, Writer, ORGANIZATION, REQUEST, USER,
};

use crate::LinkTypes;
use utils::listing_authority::{check_listing_organisation_link, check_update_link};

const ACTIVE: &[&str] = &["requests.active"];
const ARCHIVED: &[&str] = &["requests.archived"];

/// The rule for each link type, or `None` for one nothing writes.
fn spec(link_type: &LinkTypes) -> Option<Spec> {
  Some(match link_type {
    // The update chain: the author of each revision links it. Never
    // tombstoned: the records it joins stay, and an administrator's edit wrote
    // some of these links.
    LinkTypes::RequestUpdates => Spec {
      name: "RequestUpdates",
      base: End::Record(&[REQUEST]),
      target: End::Record(&[REQUEST]),
      writer: Writer::AuthorOfTarget,
      tombstone: Tombstone::Never,
    },
    LinkTypes::AllRequests => return None,
    // Written once, by the creator, at creation, and never rewritten, so it names
    // the original: readers take the latest revision's status from there, and from
    // a revision they would find none. Never tombstoned: a listing is removed,
    // never deleted (stewarding step 3), and archiving moves its status.
    LinkTypes::ActiveRequests => Spec {
      name: "ActiveRequests",
      base: End::Path(ACTIVE),
      target: End::Original(&[REQUEST]),
      writer: Writer::AuthorOfTarget,
      tombstone: Tombstone::Never,
    },
    LinkTypes::ArchivedRequests => Spec {
      name: "ArchivedRequests",
      base: End::Path(ARCHIVED),
      target: End::Record(&[REQUEST]),
      writer: Writer::AuthorOfTarget,
      // Never tombstoned, like the active list: a listing is removed, never
      // deleted, and readers take the latest revision's status.
      tombstone: Tombstone::Never,
    },
    // The creator's own user to the request. Never tombstoned: the listing stays,
    // removed or not, and so does whose it is.
    LinkTypes::UserRequests => Spec {
      name: "UserRequests",
      base: End::Record(&[USER]),
      target: End::Original(&[REQUEST]),
      writer: Writer::AuthorOfBoth,
      tombstone: Tombstone::Never,
    },
    LinkTypes::OrganizationRequests => Spec {
      name: "OrganizationRequests",
      base: End::Record(&[ORGANIZATION]),
      target: End::Original(&[REQUEST]),
      writer: Writer::AuthorOfTarget,
      tombstone: Tombstone::Never,
    },
    LinkTypes::RequestCreator => Spec {
      name: "RequestCreator",
      base: End::Record(&[REQUEST]),
      target: End::Record(&[USER]),
      writer: Writer::AuthorOfBoth,
      tombstone: Tombstone::Never,
    },
    LinkTypes::RequestOrganization => Spec {
      name: "RequestOrganization",
      base: End::Record(&[REQUEST]),
      target: End::Record(&[ORGANIZATION]),
      writer: Writer::AuthorOfBase,
      tombstone: Tombstone::Never,
    },
  })
}

pub fn validate_create_link(
  link_type: &LinkTypes,
  author: &AgentPubKey,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
  tag: &LinkTag,
) -> ExternResult<ValidateCallbackResult> {
  match spec(link_type) {
    Some(spec) => {
      let shape = check_create(&spec, author, base, target, tag)?;
      if shape != ValidateCallbackResult::Valid {
        return Ok(shape);
      }
      // The listing names the organisation at the other end (stewarding step 3).
      match link_type {
        LinkTypes::RequestUpdates => check_update_link(base, target, "RequestUpdates", "a request"),
        LinkTypes::OrganizationRequests => check_listing_organisation_link(target, base),
        LinkTypes::RequestOrganization => check_listing_organisation_link(base, target),
        _ => Ok(shape),
      }
    }
    None => Ok(unused("AllRequests")),
  }
}

pub fn validate_delete_link(
  link_type: &LinkTypes,
  link_author: &AgentPubKey,
  author: &AgentPubKey,
) -> ExternResult<ValidateCallbackResult> {
  Ok(match spec(link_type) {
    Some(spec) => check_delete(spec.name, spec.tombstone, link_author, author),
    // Nothing writes it, so a tombstone can only follow a link that was
    // never valid; the coordinator's cleanup of it stays harmless.
    None => ValidateCallbackResult::Valid,
  })
}
