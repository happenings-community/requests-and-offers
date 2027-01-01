use grants::*;
use hdi::prelude::*;
use status::*;
use utils::errors::{
  invalid, CommonValidationError, GrantValidationError, InvitationValidationError, StatusValidationError,
};
use utils::grants::{Invitation, Role, RoleGrant, RoleRevocation};

pub mod grants;
pub mod status;
mod tests;

/// Registry of all HDK entry types defined in this integrity zome.
///
/// [`Status`] is the moderation lifecycle entry used to track the approval state of any
/// entity (user, offer, request, etc.) in the network. `RoleGrant` and `RoleRevocation`
/// are the chain of grants: who holds which role, and by whose authority.
#[derive(Serialize, Deserialize)]
#[serde(tag = "type")]
#[hdk_entry_types]
#[unit_enum(UnitEntryTypes)]
pub enum EntryTypes {
  /// A moderation/lifecycle status entry for a network entity.
  Status(Status),

  /// One agent holding one role in one scope, and what authorised it: the
  /// chain of grants. `utils::grants` has the type; this zome
  /// registers it, at the index `utils::grants::ROLE_GRANT_ENTRY_INDEX`.
  RoleGrant(RoleGrant),

  /// A grant withdrawn. The grant and the acts made under it stand.
  RoleRevocation(RoleRevocation),

  /// An offer of a role or a membership to one person, accepted by their writing it
  /// themselves (ruling 46), at `utils::grants::INVITATION_ENTRY_INDEX`. Appended.
  Invitation(Invitation),
}

/// Registry of all link types defined in this integrity zome.
///
/// Links are the primary indexing mechanism on the Holochain DHT. Each variant represents
/// a distinct semantic relationship between two addressable items.
#[derive(Serialize, Deserialize)]
#[hdk_link_types]
pub enum LinkTypes {
  /// Index link from a path (`"{entity}.administrators"`) to the original action hash of
  /// an administrator entity. Enables listing all administrators for a given entity type.
  AllAdministrators,

  /// Index link from an agent's public key to the `"{entity}.administrators"` path entry hash.
  /// A roster index for listing. Whether an agent administers is asked of the grants
  /// (`can`), not of this link.
  AgentAdministrators,

  /// Update-chain link from a status entry's original action hash to the action hash of its
  /// next revision. Forms a linked-list of status revisions for audit history.
  StatusUpdates,

  /// Index link from the `"{entity}.status"` path entry hash to a status action hash.
  /// Enables listing all status entries ever created for a given entity type.
  AllStatuses,

  /// Link from an entity's original action hash to the first record of its status chain,
  /// written once and never tombstoned. Readers take the chain's newest revision.
  EntityStatus,

  /// Index link from the `"{entity}.status.accepted"` path entry hash to an entity's original
  /// action hash, written once when it is first accepted and never tombstoned. Readers ask
  /// each entity's status for which are accepted now.
  AcceptedEntity,

  // New variants are appended, never inserted. Link type discriminants are positional,
  // so inserting one renumbers every variant after it and orphans existing links.
  /// Index link from a holder's public key to one of their grants; the tag carries the
  /// grant's hash. What `can` reads.
  AgentGrants,

  /// Index link from the `"grants.{role}"` path to a grant, for listing every grant of a
  /// role. The tag carries the grant's hash.
  AllGrants,

  /// Index link from a grant to a revocation of it. `can` treats a grant with one as
  /// withdrawn.
  GrantRevocations,

  /// Index link from an invited person's User record to an invitation made to them,
  /// written by its inviter (ruling 46). Never tombstoned: an invitation is withdrawn
  /// by deleting it.
  InvitationsFor,
}

#[hdk_extern]
pub fn genesis_self_check(_data: GenesisSelfCheckData) -> ExternResult<ValidateCallbackResult> {
  Ok(ValidateCallbackResult::Valid)
}

// ============================================================================
// ROLE INDEX LINKS
// ============================================================================
//
// Every link that indexes a role holder carries, in its tag, the grant it
// indexes, and is written by the agent who wrote that grant. The grant is
// what the network trusts; the links are how a holder is found quickly.
//
// The grant indexes (`AgentGrants`, `AllGrants`, `GrantRevocations`) are
// never tombstoned: `can` reads the first and the last, so a tombstone would
// hide a grant or undo a revocation for every reader. The administrator
// roster links are tombstoned by `remove_administrator`; who may do that is
// still open (#234's list), and `can` does not read them.

/// `AllAdministrators`: path to a user entity, tag the new admin's grant.
fn validate_create_link_all_administrators(
  link_author: &AgentPubKey,
  tag: &LinkTag,
) -> ExternResult<ValidateCallbackResult> {
  validate_roster_link(link_author, tag, Role::Admin)
}

/// `AgentAdministrators`: holder's key to the path, tag the holder's grant.
fn validate_create_link_agent_administrators(
  link_author: &AgentPubKey,
  base_address: &AnyLinkableHash,
  tag: &LinkTag,
) -> ExternResult<ValidateCallbackResult> {
  validate_holder_role_link(link_author, base_address, tag, Role::Admin)
}

/// The original entry a delete points at, read back as one of this zome's types, or
/// `None` when it is not this zome's to judge: a system entry such as a capability
/// grant, whose delete Holochain shows to every integrity zome, or another zome's entry.
fn deleted_entry(
  action: &TypedAction<DeleteData>,
) -> ExternResult<Result<Option<EntryTypes>, CommonValidationError>> {
  let original = must_get_valid_record(action.deletes_address.clone())?;
  let Ok(creation) = TypedAction::<EntryCreationData>::try_from(original.action().clone()) else {
    return Ok(Err(CommonValidationError::DeleteOfNonCreation));
  };
  let EntryType::App(def) = creation.entry_type() else {
    return Ok(Ok(None));
  };
  let Some(entry) = original.entry().as_option() else {
    return Ok(Err(CommonValidationError::DeletedEntryMissing));
  };
  Ok(Ok(EntryTypes::deserialize_from_type(
    *def.zome_index,
    def.entry_index,
    entry,
  )?))
}

/// Nothing in this zome is deleted but an invitation, which its inviter withdraws:
/// a status is a history, a grant or a revocation is the record an act rests on. One function, called for the
/// record op of a delete and for the op its original's authorities receive,
/// so the rule cannot hold on one and not the other (#234).
fn validate_delete(action: &TypedAction<DeleteData>) -> ExternResult<ValidateCallbackResult> {
  match deleted_entry(action)? {
    Ok(Some(EntryTypes::Status(_))) => invalid(StatusValidationError::DeleteRefused),
    Ok(Some(EntryTypes::RoleGrant(_))) | Ok(Some(EntryTypes::RoleRevocation(_))) => {
      invalid(GrantValidationError::DeleteRefused)
    }
    // Withdrawing an invitation is its inviter's act. A grant already accepted
    // from it stands; the read side stops counting one accepted after (ruling 46).
    Ok(Some(EntryTypes::Invitation(_))) => {
      let inviter = must_get_valid_record(action.deletes_address.clone())?.action().author().clone();
      if &inviter == action.author() {
        Ok(ValidateCallbackResult::Valid)
      } else {
        invalid(InvitationValidationError::WithdrawnOnlyByInviter)
      }
    }
    // Not this zome's entry: nothing here to refuse.
    Ok(None) => Ok(ValidateCallbackResult::Valid),
    Err(reason) => invalid(reason),
  }
}

/// Every rule for a new or updated entry, run for both ops of the write.
///
/// Holochain sends the entry op and the record op of a create or update to
/// different authorities, by entry hash and by action hash, and
/// `must_get_valid_record` trusts the record authority's verdict. A rule run
/// on the entry op alone is never seen by the authority that answers for
/// the record.
fn validate_entry(
  app_entry: EntryTypes,
  author: &AgentPubKey,
  replaces: Option<&ActionHash>,
  at: Timestamp,
  prev_action: Option<&ActionHash>,
) -> ExternResult<ValidateCallbackResult> {
  let is_update = replaces.is_some();
  match app_entry {
    EntryTypes::Status(status) => validate_status(status, author, replaces, at),
    // A grant or a revocation is a record: never updated, as it is never
    // deleted. An update would be the other way to rewrite one.
    EntryTypes::RoleGrant(_) | EntryTypes::RoleRevocation(_) if is_update => {
      invalid(GrantValidationError::UpdateRefused)
    }
    EntryTypes::RoleGrant(grant) => validate_role_grant(author, &grant, prev_action),
    EntryTypes::RoleRevocation(revocation) => validate_role_revocation(author, &revocation),
    EntryTypes::Invitation(_) if is_update => invalid(InvitationValidationError::UpdateRefused),
    EntryTypes::Invitation(invitation) => validate_invitation(author, &invitation),
  }
}

// ============================================================================
// VALIDATE CALLBACK
// ============================================================================

/// HDK integrity validation callback. Dispatches every DHT operation to the appropriate
/// type-specific validator.
///
/// - `CreateEntry` and `CreateRecord` ops for a create or update are routed to the
///   entry-type validators (e.g., `validate_status`) through [`validate_entry`].
/// - `Link` ops (create and delete) are routed to link-type validators.
/// - All other ops (agent activity, countersigning, etc.) return `Valid` by default.
#[hdk_extern]
pub fn validate(op: Op) -> ExternResult<ValidateCallbackResult> {
  // Fast path. `op.flattened()` below is the expensive call. Agent-activity
  // ops are the only ones Holochain delivers to every integrity zome in the
  // DNA, and no zome here has a rule for them, so that is the one op kind
  // skipped. Every other op kind reaches only the zome that owns its type and
  // still goes through `flattened()` exactly as before.
  //
  // WARNING: if you ever add a rule for agent-activity ops to this zome, you
  // must delete this guard here first. It returns Valid before the match below
  // ever sees the op, so the new rule would silently never run.
  if matches!(&op, Op::AgentActivity(_)) {
    return Ok(ValidateCallbackResult::Valid);
  }

  match op.flattened::<EntryTypes, LinkTypes>()? {
    FlatOp::CreateEntry(store_entry) => match store_entry {
      OpEntry::CreateEntry { app_entry, action } => {
        validate_entry(app_entry, action.author(), None, action.timestamp(), action.prev_action())
      }
      OpEntry::UpdateEntry { app_entry, action, .. } => {
        validate_entry(app_entry, action.author(), Some(&action.original_action_address), action.timestamp(), action.prev_action())
      }
      _ => Ok(ValidateCallbackResult::Valid),
    },
    FlatOp::CreateRecord(store_record) => match store_record {
      OpRecord::CreateEntry { app_entry, action } => {
        validate_entry(app_entry, action.author(), None, action.timestamp(), action.prev_action())
      }
      OpRecord::UpdateEntry { app_entry, action, .. } => {
        validate_entry(app_entry, action.author(), Some(&action.original_action_address), action.timestamp(), action.prev_action())
      }
      // Nothing in this zome is deleted but an invitation, by its inviter: a
      // status is a history, a grant or a revocation is the record an act rests
      // on. Routed here rather than left to fall through (#234).
      OpRecord::DeleteEntry { action } => validate_delete(&action),
      _ => Ok(ValidateCallbackResult::Valid),
    },
    // The same two rules again, for the authorities of the *original*: an
    // update or a delete is also delivered, as its own op, to whoever holds
    // the record it changes, and that authority never sees the record op
    // above. Left to fall through, it would mark a grant deleted on the word
    // of a node whose own record authority had refused the delete.
    FlatOp::Update(OpUpdate::Entry { app_entry, action }) => {
      validate_entry(app_entry, action.author(), Some(&action.original_action_address), action.timestamp(), action.prev_action())
    }
    FlatOp::Delete(OpDelete { action }) => validate_delete(&action),
    FlatOp::Link(OpLink::CreateLink { link_type, action }) => {
      let author = action.author();
      let base = &action.base_address;
      let target = &action.target_address;
      let tag = &action.tag;
      match link_type {
        LinkTypes::AllAdministrators => validate_create_link_all_administrators(author, tag),
        LinkTypes::AgentAdministrators => {
          validate_create_link_agent_administrators(author, base, tag)
        }
        LinkTypes::AgentGrants => validate_grant_index_link(author, base, target, tag, true),
        LinkTypes::AllGrants => validate_grant_index_link(author, base, target, tag, false),
        LinkTypes::GrantRevocations => validate_grant_revocation_link(author, base, target),
        LinkTypes::EntityStatus => validate_create_link_entity_status(author, base, target),
        LinkTypes::AcceptedEntity => validate_create_link_accepted_entity(author, target, tag),
        LinkTypes::StatusUpdates => validate_create_link_status_updates(
          action.clone(),
          base.clone(),
          target.clone(),
          tag.clone(),
        ),
        LinkTypes::AllStatuses => validate_create_link_all_statuses(target),
        LinkTypes::InvitationsFor => validate_invitations_for_link(author, base, target),
      }
    }
    FlatOp::Link(OpLink::DeleteLink {
      link_type,
      action,
      original_action,
    }) => match link_type {
      LinkTypes::StatusUpdates => validate_delete_link_status_updates(
        action.clone(),
        original_action.clone(),
        action.base_address.clone(),
        original_action.target_address.clone(),
        original_action.tag.clone(),
      ),
      // The grant indexes are what `can` reads. A tombstone on a holder's
      // index would hide their grant from every reader; one on a revocation
      // link would bring a revoked grant back. No coordinator tombstones
      // them, so every such delete is a forgery.
      LinkTypes::AgentGrants | LinkTypes::AllGrants | LinkTypes::GrantRevocations => {
        invalid(GrantValidationError::IndexTombstoneRefused)
      }
      LinkTypes::InvitationsFor => invalid(InvitationValidationError::IndexTombstoneRefused),
      // A status is read from its chain of records, never from which links remain, so
      // none of its links is ever tombstoned: a tombstone carries no grant, and these
      // were open to anyone, who could hide an acceptance or a status outright.
      LinkTypes::EntityStatus => invalid(StatusValidationError::IndexTombstoneRefused("EntityStatus".into())),
      LinkTypes::AcceptedEntity => invalid(StatusValidationError::IndexTombstoneRefused("AcceptedEntity".into())),
      LinkTypes::AllStatuses => invalid(StatusValidationError::IndexTombstoneRefused("AllStatuses".into())),
      // The administrator roster is an index: removing an administrator revokes
      // their grant and the roster lists only holders whose grant stands. A
      // tombstone carries no grant, so one open to anyone could hide an
      // administrator from the list; none is written (#234).
      LinkTypes::AllAdministrators | LinkTypes::AgentAdministrators => {
        invalid(GrantValidationError::RosterTombstoneRefused)
      }
    },
    _ => Ok(ValidateCallbackResult::Valid),
  }
}

#[cfg(test)]
mod record_op_tests {
  //! A create or update reaches the DHT as two ops that go to different
  //! authorities, `CreateEntry` by entry hash and `CreateRecord` by action hash,
  //! and `must_get_valid_record` asks the record authority. So every rule the
  //! entry op runs must give the same verdict on the record op.
  use hdi::prelude::*;
  use utils::validation_harness::{create_ops, set_zome_types, update_ops, when};

  use crate::{validate, EntryTypes, LinkTypes, Status};

  fn unknown_status() -> SerializedBytes {
    Status {
      status_type: "bogus".to_string(),
      reason: None,
      suspended_until: None,
      grant: None,
      entity: None,
    }
    .try_into()
    .unwrap()
  }

  fn verdicts((entry_op, record_op): (Op, Op)) -> (ValidateCallbackResult, ValidateCallbackResult) {
    set_zome_types(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN);
    let entry = validate(entry_op).unwrap();
    let record = validate(record_op).unwrap();
    println!("entry op:  {entry:?}\nrecord op: {record:?}");
    (entry, record)
  }

  #[test]
  fn a_create_the_entry_op_refuses_is_refused_on_the_record_op_too() {
    let (entry, record) = verdicts(create_ops(0, unknown_status()));
    assert_eq!(
      entry,
      ValidateCallbackResult::Invalid("Invalid status type: bogus".into())
    );
    assert_eq!(record, entry);
  }

  /// A temporary suspension ending `offset` microseconds after the harness's action.
  fn suspended_until(offset: i64) -> SerializedBytes {
    Status {
      status_type: "suspended temporarily".to_string(),
      reason: Some("a reason".to_string()),
      suspended_until: Some(Timestamp::from_micros(when().as_micros() + offset)),
      grant: None,
      entity: None,
    }
    .try_into()
    .unwrap()
  }

  const ENDS_BEFORE: &str = "a temporary suspension must end after the moment it is written";

  /// A suspension's end is a timestamp checked against the writing action, on every op
  /// that carries it. Goes red if the rule is dropped, or measured from anything but
  /// the action's own timestamp.
  #[test]
  fn a_suspension_that_ends_at_or_before_its_writing_is_refused_on_every_op() {
    for offset in [-1, 0] {
      for (entry, record) in [
        verdicts(create_ops(0, suspended_until(offset))),
        verdicts(update_ops(0, suspended_until(offset))),
      ] {
        assert_eq!(entry, ValidateCallbackResult::Invalid(ENDS_BEFORE.into()));
        assert_eq!(record, entry);
      }
      set_zome_types(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN);
      assert_eq!(
        validate(utils::validation_harness::update_op_for_the_original(
          0,
          suspended_until(offset)
        ))
        .unwrap(),
        ValidateCallbackResult::Invalid(ENDS_BEFORE.into())
      );
    }
  }

  /// One microsecond later passes this rule; what refuses it then is a later rule
  /// (the entity, since the harness's status names none).
  #[test]
  fn a_suspension_that_ends_after_its_writing_passes_the_rule() {
    let (entry, record) = verdicts(update_ops(0, suspended_until(1)));
    assert!(
      matches!(&entry, ValidateCallbackResult::Invalid(r) if r != ENDS_BEFORE),
      "{entry:?}"
    );
    assert_eq!(record, entry);
  }

  #[test]
  fn an_update_the_entry_op_refuses_is_refused_on_the_record_op_too() {
    let (entry, record) = verdicts(update_ops(0, unknown_status()));
    assert_eq!(
      entry,
      ValidateCallbackResult::Invalid("Invalid status type: bogus".into())
    );
    assert_eq!(record, entry);
  }

  // -- The ops the *original* receives --
  //
  // An update or a delete is delivered a second time, as its own op, to the
  // authorities of the record it changes. They never see the record op, so a
  // rule that ran there alone would let them mark a grant updated or deleted.
  // A Sweettest cannot show this: the author's own conductor validates every
  // op of a commit and refuses on the first, which here is the record op.

  use utils::grants::{Authority, RoleGrant};
  use utils::validation_harness::{
    created_cap_grant, created_record, created_record_by, delete_ops,
    set_zome_types_holding, update_op_for_the_original, update_ops_of,
  };

  use crate::UnitEntryTypes;

  fn a_grant() -> SerializedBytes {
    RoleGrant {
      role: "admin".to_string(),
      holder: AgentPubKey::from_raw_36(vec![9; 36]),
      scope: None,
      authority: Authority::Progenitor {
        signature: Signature([0; SIGNATURE_BYTES]),
      },
    }
    .try_into()
    .unwrap()
  }

  fn delete_verdicts(original: Record) -> (ValidateCallbackResult, ValidateCallbackResult) {
    let (record_op, original_op) = delete_ops(&original);
    set_zome_types_holding(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN, vec![original]);
    let record = validate(record_op).unwrap();
    let at_the_original = validate(original_op).unwrap();
    println!("record op: {record:?}\noriginal's op: {at_the_original:?}");
    (record, at_the_original)
  }

  /// Goes red if the `FlatOp::Update` arm is removed from `validate`.
  #[test]
  fn an_update_of_a_grant_is_refused_on_the_op_the_original_receives() {
    set_zome_types(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN);
    let verdict = validate(update_op_for_the_original(
      UnitEntryTypes::RoleGrant as u8,
      a_grant(),
    ))
    .unwrap();
    assert_eq!(
      verdict,
      ValidateCallbackResult::Invalid("a grant or a revocation is never updated".into())
    );
  }

  /// Goes red if the `FlatOp::Delete` arm is removed from `validate`.
  #[test]
  fn a_delete_of_a_grant_is_refused_on_both_ops() {
    let refusal = ValidateCallbackResult::Invalid(
      "A grant or a revocation is a record and cannot be deleted; revoke a grant instead".into(),
    );
    let (record, at_the_original) =
      delete_verdicts(created_record(UnitEntryTypes::RoleGrant as u8, a_grant()));
    assert_eq!(record, refusal);
    assert_eq!(at_the_original, refusal);
  }

  /// Goes red if the `FlatOp::Delete` arm is removed from `validate`.
  #[test]
  fn a_withdrawal_by_its_inviter_passes_and_by_anyone_else_is_refused_on_both_ops() {
    let invitation: SerializedBytes = utils::grants::Invitation {
      invitee: ActionHash::from_raw_36(vec![5; 36]),
      offer: utils::grants::Offer::Role { role: "admin".to_string(), scope: None },
      grant: ActionHash::from_raw_36(vec![6; 36]),
    }
    .try_into()
    .unwrap();
    let original = created_record(UnitEntryTypes::Invitation as u8, invitation);
    let (record, at_the_original) = delete_verdicts(original.clone());
    assert_eq!(record, ValidateCallbackResult::Valid, "its inviter withdraws it");
    assert_eq!(at_the_original, ValidateCallbackResult::Valid, "on both ops");

    let (record_op, original_op) = utils::validation_harness::delete_ops_by(&original, AgentPubKey::from_raw_36(vec![2; 36]));
    set_zome_types_holding(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN, vec![original]);
    let refusal = ValidateCallbackResult::Invalid("an invitation is withdrawn only by its inviter".into());
    assert_eq!(validate(record_op).unwrap(), refusal, "anyone else's withdrawal is refused on the record op");
    assert_eq!(validate(original_op).unwrap(), refusal, "and on the op the original's authorities receive");
  }

  fn status_of(status_type: &str, entity: Option<ActionHash>) -> Status {
    Status { status_type: status_type.to_string(), reason: None, suspended_until: None, grant: None, entity }
  }

  /// Goes red if `validate_status` stops requiring an entity, or lets a revision name
  /// another one.
  #[test]
  fn a_status_names_its_entity_and_keeps_it_on_every_op() {
    let theirs = ActionHash::from_raw_36(vec![5; 36]);
    let nameless: SerializedBytes = status_of("pending", None).try_into().unwrap();
    let (entry, record) = (create_ops(0, nameless.clone()).0, create_ops(0, nameless).1);
    set_zome_types_holding(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN, vec![]);
    let missing = ValidateCallbackResult::Invalid("a status names the record it belongs to".into());
    assert_eq!(validate(entry).unwrap(), missing, "a status without an entity (entry op)");
    assert_eq!(validate(record).unwrap(), missing, "a status without an entity (record op)");

    let original = created_record(UnitEntryTypes::Status as u8, status_of("accepted", Some(theirs)).try_into().unwrap());
    set_zome_types_holding(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN, vec![original.clone()]);
    let moved: SerializedBytes = status_of("archived", Some(ActionHash::from_raw_36(vec![6; 36]))).try_into().unwrap();
    let changed = ValidateCallbackResult::Invalid("a status keeps the record it belongs to".into());
    let (entry, record, at_the_original) = update_ops_of(UnitEntryTypes::Status as u8, &original, moved, when());
    for (op, name) in [(entry, "entry"), (record, "record"), (at_the_original, "original's")] {
      assert_eq!(validate(op).unwrap(), changed, "a revision naming another entity ({name} op)");
    }
  }

  /// Goes red if the author check on an entity's first status is dropped.
  #[test]
  fn an_entitys_first_status_is_written_by_its_author() {
    let mine = created_record(UnitEntryTypes::Status as u8, status_of("accepted", None).try_into().unwrap());
    let someone_elses = created_record_by(UnitEntryTypes::Status as u8, status_of("accepted", None).try_into().unwrap(), AgentPubKey::from_raw_36(vec![2; 36]));
    for (entity, verdict) in [
      (&mine, ValidateCallbackResult::Valid),
      (&someone_elses, ValidateCallbackResult::Invalid("an entity's first status is written by the entity's author".into())),
    ] {
      set_zome_types_holding(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN, vec![entity.clone()]);
      let pending: SerializedBytes = status_of("pending", Some(entity.action_address().clone())).try_into().unwrap();
      let (entry, record) = create_ops(0, pending);
      assert_eq!(validate(entry).unwrap(), verdict);
      assert_eq!(validate(record).unwrap(), verdict);
    }
  }

  #[test]
  fn a_delete_of_a_status_is_refused_on_both_ops() {
    let status: SerializedBytes = Status {
      status_type: "accepted".to_string(),
      reason: None,
      suspended_until: None,
      grant: None,
      entity: None,
    }
    .try_into()
    .unwrap();
    let refusal = ValidateCallbackResult::Invalid("Status cannot be deleted".into());
    let (record, at_the_original) =
      delete_verdicts(created_record(UnitEntryTypes::Status as u8, status));
    assert_eq!(record, refusal);
    assert_eq!(at_the_original, refusal);
  }

  /// Holochain shows the delete of a capability grant to every integrity zome. It is
  /// not this zome's entry, so there is nothing here to refuse: refusing it would stop
  /// any agent ever deleting a capability grant on this network.
  ///
  /// Goes red if `deleted_entry` treats an entry that is not an app entry as an error.
  #[test]
  fn a_delete_of_a_capability_grant_is_not_this_zomes_to_refuse() {
    let (record, at_the_original) = delete_verdicts(created_cap_grant());
    assert_eq!(record, ValidateCallbackResult::Valid);
    assert_eq!(at_the_original, ValidateCallbackResult::Valid);
  }
}
