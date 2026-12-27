pub mod organization;
mod links;
pub mod removal;
mod tests;
pub mod user;

pub use organization::*;
pub use removal::*;
pub use user::*;

use hdi::prelude::*;
use utils::errors::{invalid, CommonValidationError, OrganizationValidationError, UserValidationError};
use utils::grants::{Ability, Role};

#[derive(Serialize, Deserialize)]
#[serde(tag = "type")]
#[hdk_entry_types]
#[unit_enum(UnitEntryTypes)]
pub enum EntryTypes {
  User(User),
  Organization(Organization),
  /// Someone removed from an organisation, or leaving it (ruling 47). Appended.
  Removal(Removal),
}

#[derive(Serialize, Deserialize)]
#[hdk_link_types]
pub enum LinkTypes {
  // Users Links
  UserUpdates,
  AllUsers,
  MyUser,
  UserAgents,
  UserStatus,
  UserOrganizations,

  // Organizations Links
  OrganizationUpdates,
  AllOrganizations,
  OrganizationCoordinators,
  OrganizationMembers,
  OrganizationStatus,
  OrganizationContacts,
  /// From an organisation to each removal of one of its member, coordinator or
  /// contact links. Appended: link types are positional.
  OrganizationRemovals,
}

#[hdk_extern]
pub fn genesis_self_check(_data: GenesisSelfCheckData) -> ExternResult<ValidateCallbackResult> {
  Ok(ValidateCallbackResult::Valid)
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
  update_of: Option<&ActionHash>,
) -> ExternResult<ValidateCallbackResult> {
  match app_entry {
    EntryTypes::User(user) => {
      let content = validate_user(user)?;
      match update_of {
        // A profile is its author's alone. Each revision is checked against the one it
        // replaces, so every revision of a chain has the create's author.
        Some(previous)
          if content == ValidateCallbackResult::Valid
            && must_get_valid_record(previous.clone())?.action().author() != author =>
        {
          invalid(UserValidationError::UpdateNotByAuthor)
        }
        _ => Ok(content),
      }
    }
    EntryTypes::Organization(organization) => {
      validate_organization_write(organization, author, update_of)
    }
    EntryTypes::Removal(_) if update_of.is_some() => invalid(OrganizationValidationError::RemovalIsARecord),
    EntryTypes::Removal(removal) => validate_removal(author, &removal),
  }
}

/// Validates the provided `Op` to ensure the entry and link types adhere to the defined constraints.
#[allow(clippy::collapsible_match, clippy::single_match)]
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
        return validate_entry(app_entry, action.author(), None);
      }
      OpEntry::UpdateEntry { app_entry, action } => {
        return validate_entry(
          app_entry,
          action.author(),
          Some(&action.original_action_address),
        );
      }
      _ => (),
    },
    // The same rules again for the authorities of the *original*: an update is
    // also delivered, as its own op, to whoever holds the record it changes,
    // and that authority never sees the record op below. Left to fall through,
    // it would show an update whose own record authority had refused it.
    FlatOp::Update(OpUpdate::Entry { app_entry, action }) => {
      return validate_entry(
        app_entry,
        action.author(),
        Some(&action.original_action_address),
      );
    }
    // Likewise a delete: the original's authorities get it as its own op and
    // never see the record op. Left to fall through, a refused delete of a
    // Removal would still mark the removal deleted there, and readers that
    // `get` it would count the removed member again (#234).
    FlatOp::Delete(OpDelete { action }) => return validate_delete(&action),
    FlatOp::CreateRecord(store_record) => match store_record {
      OpRecord::CreateEntry { app_entry, action } => {
        return validate_entry(app_entry, action.author(), None);
      }
      OpRecord::UpdateEntry { app_entry, action } => {
        return validate_entry(
          app_entry,
          action.author(),
          Some(&action.original_action_address),
        );
      }
      OpRecord::DeleteEntry { action } => return validate_delete(&action),
      _ => (),
    },
    FlatOp::Link(OpLink::CreateLink { link_type, action }) => match link_type {
      LinkTypes::OrganizationMembers => {
        return validate_create_link_organization_membership(
          action.author(),
          &action.base_address,
          &action.target_address,
          &action.tag,
          "members",
          Ability::AddMembers,
        );
      }
      LinkTypes::OrganizationCoordinators => {
        return validate_create_link_organization_membership(
          action.author(),
          &action.base_address,
          &action.target_address,
          &action.tag,
          "coordinators",
          Ability::Grant(Role::OrgCoordinator),
        );
      }
      LinkTypes::OrganizationRemovals => {
        return validate_create_link_organization_removals(
          action.author(),
          &action.base_address,
          &action.target_address,
        );
      }
      // The update-chain rules (`validate_update_link`).
      LinkTypes::UserUpdates => {
        return validate_create_link_user_updates(
          action.author(),
          &action.base_address,
          &action.target_address,
        );
      }
      LinkTypes::OrganizationUpdates => {
        return validate_create_link_organization_updates(
          action.author(),
          &action.base_address,
          &action.target_address,
        );
      }
      // The two links that say who a member is (#473).
      LinkTypes::UserAgents | LinkTypes::MyUser => {
        return validate_create_identity_link(
          &link_type,
          &action.base_address,
          &action.target_address,
          action.author(),
        );
      }
      other => {
        return links::validate_create_link(
          &other,
          action.author(),
          &action.base_address,
          &action.target_address,
          &action.tag,
        );
      }
    },
    FlatOp::Link(OpLink::DeleteLink {
      link_type,
      action,
      original_action,
    }) => match link_type {
      LinkTypes::UserUpdates => {
        return validate_delete_link_user_updates(
          action.clone(),
          original_action.clone(),
          action.base_address.clone(),
          original_action.target_address.clone(),
          original_action.tag.clone(),
        );
      }
      LinkTypes::OrganizationUpdates => {
        return validate_delete_link_organization_updates(
          action.clone(),
          original_action.clone(),
          action.base_address.clone(),
          original_action.target_address.clone(),
          original_action.tag.clone(),
        );
      }
      // Who belongs to an organisation is ended by a removal record, never a
      // tombstone, and the removal index is a record too (ruling 47).
      LinkTypes::OrganizationMembers
      | LinkTypes::OrganizationCoordinators
      | LinkTypes::OrganizationContacts
      | LinkTypes::OrganizationRemovals => {
        return invalid(OrganizationValidationError::MembershipTombstoneRefused);
      }
      // the links that say who a member is are never tombstoned, by anyone (documentation/architecture/validation.md)
      LinkTypes::UserAgents | LinkTypes::MyUser => {
        return invalid(UserValidationError::IdentityLinkDeleteRefused);
      }
      other => {
        return Ok(links::validate_delete_link(&other, original_action.author(), action.author()));
      }
    },
    _ => (),
  }
  Ok(ValidateCallbackResult::Valid)
}

/// Whether `hash` is a User record written by `author`.
///
/// `UserAgents` and `MyUser` decide who a member is: `get_user_agents` reads
/// `UserAgents`, and `send_message` encrypts a copy of every message to each
/// key it returns. A link anchored at someone else's User would hand its
/// writer that member's messages, so both links must belong to the User's
/// own author.
/// The record at a link's end and which of this zome's entries it carries, or
/// none when it is not one of them. The kind is read from the entry type the
/// action declares, not from what the bytes happen to decode as: two entry
/// types with the same fields would otherwise pass for each other.
pub(crate) fn entry_at(hash: &AnyLinkableHash) -> ExternResult<Option<(Record, EntryTypes)>> {
  let Some(action_hash) = hash.clone().into_action_hash() else {
    return Ok(None);
  };
  let record = must_get_valid_record(action_hash)?;
  let Ok(creation) = TypedAction::<EntryCreationData>::try_from(record.action().clone()) else {
    return Ok(None);
  };
  let EntryType::App(app_entry_type) = creation.entry_type() else {
    return Ok(None);
  };
  let Some(entry) = record.entry().as_option() else {
    return Ok(None);
  };
  let kind = EntryTypes::deserialize_from_type(
    *app_entry_type.zome_index,
    app_entry_type.entry_index,
    entry,
  )?;
  Ok(kind.map(|kind| (record, kind)))
}

/// The rule for a link from a record to one of its updates (`UserUpdates`,
/// `OrganizationUpdates`). Readers take the newest such link as the record's
/// latest revision, so the link has to be as good as the update it names:
///
/// - it starts at the record's `Create`, of the kind `is_kind` accepts;
/// - it points at an `Update` of the same kind, in the chain that `Create` roots;
/// - it is written by that update's author.
///
/// The update itself has passed its own rule, so for an organisation that is its
/// creator or a grant holder. Without the last two, anyone could point a record
/// at an entry of their own, or back at someone else's old revision. A revision's
/// own author can still link it again; `validation.md` lists that.
pub(crate) fn validate_update_link(
  link_author: &AgentPubKey,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
  is_kind: fn(&EntryTypes) -> bool,
  name: &str,
  kind: &str,
) -> ExternResult<ValidateCallbackResult> {
  match entry_at(base)? {
    Some((record, entry)) if is_kind(&entry) && matches!(record.action().data, ActionData::Create(_)) => {}
    _ => {
      return invalid(CommonValidationError::UpdatesLinkBase {
        name: name.to_string(),
        kind: kind.to_string(),
      })
    }
  }
  let update = match entry_at(target)? {
    Some((record, entry)) if is_kind(&entry) && matches!(record.action().data, ActionData::Update(_)) => {
      record
    }
    _ => return invalid(updates_link_target(name, kind)),
  };
  let Some(target_hash) = target.clone().into_action_hash() else {
    return invalid(updates_link_target(name, kind));
  };
  match utils::grants::chain_root(&target_hash)? {
    Ok((root, _)) if AnyLinkableHash::from(root.clone()) == *base => {}
    Ok(_) => {
      return invalid(CommonValidationError::UpdatesLinkOtherRecord(name.to_string()))
    }
    Err(reason) => return invalid(reason),
  }
  if update.action().author() != link_author {
    return invalid(CommonValidationError::UpdatesLinkAuthor(name.to_string()));
  }
  Ok(ValidateCallbackResult::Valid)
}

fn updates_link_target(name: &str, kind: &str) -> CommonValidationError {
  CommonValidationError::UpdatesLinkTarget { name: name.to_string(), kind: kind.to_string() }
}

fn is_user_authored_by(hash: &AnyLinkableHash, author: &AgentPubKey) -> ExternResult<bool> {
  Ok(match entry_at(hash)? {
    Some((record, EntryTypes::User(_))) => {
      matches!(record.action().data, ActionData::Create(_)) && record.action().author() == author
    }
    _ => false,
  })
}

/// Who may write the two links that say who a member is.
fn validate_create_identity_link(
  link_type: &LinkTypes,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
  author: &AgentPubKey,
) -> ExternResult<ValidateCallbackResult> {
  match link_type {
    LinkTypes::UserAgents => {
      if !is_user_authored_by(base, author)? {
        return invalid(UserValidationError::AgentsLinkFromForeignUser);
      }
      // A second device of the same member needs a rule of its own (a proof
      // from the first key); until then a User has exactly its author's key.
      if target.clone().into_agent_pub_key().as_ref() != Some(author) {
        return invalid(UserValidationError::AgentsLinkToForeignKey);
      }
    }
    LinkTypes::MyUser => {
      if base.clone().into_agent_pub_key().as_ref() != Some(author) {
        return invalid(UserValidationError::MyUserLinkFromForeignKey);
      }
      if !is_user_authored_by(target, author)? {
        return invalid(UserValidationError::MyUserLinkToForeignUser);
      }
    }
    _ => (),
  }
  Ok(ValidateCallbackResult::Valid)
}

#[cfg(test)]
mod record_op_tests {
  //! A create or update reaches the DHT as two ops that go to different
  //! authorities, `CreateEntry` by entry hash and `CreateRecord` by action hash,
  //! and `must_get_valid_record` asks the record authority. So every rule the
  //! entry op runs must give the same verdict on the record op.
  use hdi::prelude::*;
  use utils::validation_harness::{
    create_ops, created_record, created_record_by, delete_ops, delete_ops_by, set_zome_types,
    set_zome_types_holding, update_op_for_the_original, update_ops, update_ops_of, when,
  };

  use crate::{validate, EntryTypes, LinkTypes, Organization, Removal, User};

  const USER: u8 = 0;
  const ORGANIZATION: u8 = 1;
  const REMOVAL: u8 = 2;

  /// Both verdicts on a delete of `original`: the record op its own authority
  /// checks, and the delete op the original's authorities receive.
  fn delete_verdicts(original: Record) -> (ValidateCallbackResult, ValidateCallbackResult) {
    let (record_op, original_op) = delete_ops(&original);
    set_zome_types_holding(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN, vec![original]);
    let record = validate(record_op).unwrap();
    let at_the_original = validate(original_op).unwrap();
    println!("record op: {record:?}\noriginal's op: {at_the_original:?}");
    (record, at_the_original)
  }

  /// A removal is what ends a membership, and readers that `get` it would count
  /// the removed member again if it read as deleted anywhere.
  /// Goes red if the `FlatOp::Delete` arm is removed from `validate`.
  #[test]
  fn a_delete_of_a_removal_is_refused_on_both_ops() {
    let removal: SerializedBytes = Removal {
      link: ActionHash::from_raw_36(vec![7; 36]),
      grant: Some(ActionHash::from_raw_36(vec![8; 36])),
      device: None,
      reason: None,
    }
    .try_into()
    .unwrap();
    let refusal = ValidateCallbackResult::Invalid("a removal is a record: never updated or deleted".into());
    let (record, at_the_original) = delete_verdicts(created_record(REMOVAL, removal));
    assert_eq!(record, refusal);
    assert_eq!(at_the_original, refusal);
  }

  /// Goes red if the `FlatOp::Delete` arm is removed from `validate`.
  #[test]
  fn a_delete_of_a_user_is_refused_on_both_ops() {
    let mut user = nameless_user_struct();
    user.name = "Jo Bloggs".to_string();
    let bytes: SerializedBytes = user.try_into().unwrap();
    let refusal = ValidateCallbackResult::Invalid("User profile cannot be deleted".into());
    let (record, at_the_original) = delete_verdicts(created_record(USER, bytes));
    assert_eq!(record, refusal);
    assert_eq!(at_the_original, refusal);
  }

  /// Goes red if the author check on a `User` update is dropped from `validate_entry`.
  #[test]
  fn a_user_is_updated_by_its_author_and_refused_from_anyone_else_on_every_op() {
    let mut user = nameless_user_struct();
    user.name = "Jo Bloggs".to_string();
    let bytes: SerializedBytes = user.try_into().unwrap();
    let theirs = created_record(USER, bytes.clone());
    set_zome_types_holding(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN, vec![theirs.clone()]);
    let (entry, record, original) = update_ops_of(USER, &theirs, bytes.clone(), when());
    for (op, name) in [(entry, "entry"), (record, "record"), (original, "original's")] {
      assert_eq!(validate(op).unwrap(), ValidateCallbackResult::Valid, "its author updates it ({name} op)");
    }

    let someone_elses = created_record_by(USER, bytes.clone(), AgentPubKey::from_raw_36(vec![2; 36]));
    set_zome_types_holding(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN, vec![someone_elses.clone()]);
    let refusal = ValidateCallbackResult::Invalid("a User is updated only by its author".into());
    let (entry, record, original) = update_ops_of(USER, &someone_elses, bytes, when());
    for (op, name) in [(entry, "entry"), (record, "record"), (original, "original's")] {
      assert_eq!(validate(op).unwrap(), refusal, "anyone else's update is refused ({name} op)");
    }
  }

  /// Goes red if the name check is dropped from `validate_organization_write`.
  #[test]
  fn an_organisations_name_never_changes_on_any_update_op() {
    let original = created_record(ORGANIZATION, sample_organization_struct().try_into().unwrap());
    set_zome_types_holding(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN, vec![original.clone()]);

    let mut edited = sample_organization_struct();
    edited.description = "We grow vegetables".to_string();
    edited.also_known_as = Some("The Plots".to_string());
    let (entry, record, at_the_original) = update_ops_of(ORGANIZATION, &original, edited.try_into().unwrap(), when());
    for (op, name) in [(entry, "entry"), (record, "record"), (at_the_original, "original's")] {
      assert_eq!(validate(op).unwrap(), ValidateCallbackResult::Valid, "its creator edits the rest ({name} op)");
    }

    let mut renamed = sample_organization_struct();
    renamed.name = "Allotment Society Ltd".to_string();
    let refusal = ValidateCallbackResult::Invalid("An organisation's name never changes".into());
    let (entry, record, at_the_original) = update_ops_of(ORGANIZATION, &original, renamed.try_into().unwrap(), when());
    for (op, name) in [(entry, "entry"), (record, "record"), (at_the_original, "original's")] {
      assert_eq!(validate(op).unwrap(), refusal, "a new name is refused, even from its creator ({name} op)");
    }
  }

  /// Goes red if the creator check on an `Organization` delete is dropped from
  /// `validate_delete`.
  #[test]
  fn an_organisation_is_deleted_by_its_creator_and_refused_from_anyone_else_on_both_ops() {
    let bytes: SerializedBytes = sample_organization_struct().try_into().unwrap();
    let original = created_record(ORGANIZATION, bytes);
    let (record, at_the_original) = delete_verdicts(original.clone());
    assert_eq!(record, ValidateCallbackResult::Valid, "its creator withdraws it");
    assert_eq!(at_the_original, ValidateCallbackResult::Valid, "on both ops");

    let (record_op, original_op) = delete_ops_by(&original, AgentPubKey::from_raw_36(vec![2; 36]));
    set_zome_types_holding(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN, vec![original]);
    let refusal = ValidateCallbackResult::Invalid("an organisation is deleted only by its creator".into());
    assert_eq!(validate(record_op).unwrap(), refusal, "anyone else's delete is refused on the record op");
    assert_eq!(validate(original_op).unwrap(), refusal, "and on the op the original's authorities receive");
  }

  fn nameless_user_struct() -> User {
    User {
      name: String::new(),
      nickname: "Jo".to_string(),
      bio: String::new(),
      picture: None,
      user_type: "advocate".to_string(),
      email: "jo@example.org".to_string(),
      phone: None,
      time_zone: "Europe/London".to_string(),
      location: "Colchester".to_string(),
    }
  }

  fn nameless_user() -> SerializedBytes {
    User {
      name: String::new(),
      nickname: "Jo".to_string(),
      bio: String::new(),
      picture: None,
      user_type: "advocate".to_string(),
      email: "jo@example.org".to_string(),
      phone: None,
      time_zone: "Europe/London".to_string(),
      location: "Colchester".to_string(),
    }
    .try_into()
    .unwrap()
  }

  fn sample_organization_struct() -> Organization {
    Organization {
      name: "Allotment Society".to_string(),
      description: String::new(),
      also_known_as: Some("The Allotments".to_string()),
      logo: None,
      email: "hello@example.org".to_string(),
      urls: vec![],
      location: "Colchester".to_string(),
      grant: None,
    }
  }

  fn nameless_organization() -> SerializedBytes {
    Organization {
      name: "  ".to_string(),
      description: String::new(),
      also_known_as: None,
      logo: None,
      email: "hello@example.org".to_string(),
      urls: vec![],
      location: "Colchester".to_string(),
      grant: None,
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
  fn a_user_create_the_entry_op_refuses_is_refused_on_the_record_op_too() {
    let (entry, record) = verdicts(create_ops(USER, nameless_user()));
    assert_eq!(
      entry,
      ValidateCallbackResult::Invalid("User name cannot be empty".into())
    );
    assert_eq!(record, entry);
  }

  #[test]
  fn a_user_update_the_entry_op_refuses_is_refused_on_the_record_op_too() {
    let (entry, record) = verdicts(update_ops(USER, nameless_user()));
    assert_eq!(
      entry,
      ValidateCallbackResult::Invalid("User name cannot be empty".into())
    );
    assert_eq!(record, entry);
  }

  #[test]
  fn an_organization_create_the_entry_op_refuses_is_refused_on_the_record_op_too() {
    let (entry, record) = verdicts(create_ops(ORGANIZATION, nameless_organization()));
    assert_eq!(
      entry,
      ValidateCallbackResult::Invalid("An organisation needs a name".into())
    );
    assert_eq!(record, entry);
  }

  #[test]
  fn an_organization_update_the_entry_op_refuses_is_refused_on_the_record_op_too() {
    let (entry, record) = verdicts(update_ops(ORGANIZATION, nameless_organization()));
    assert_eq!(
      entry,
      ValidateCallbackResult::Invalid("An organisation needs a name".into())
    );
    assert_eq!(record, entry);
  }

  /// Goes red if the `FlatOp::Update` arm is removed from `validate`.
  #[test]
  fn a_user_update_the_entry_op_refuses_is_refused_on_the_op_the_original_receives() {
    set_zome_types(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN);
    let verdict = validate(update_op_for_the_original(USER, nameless_user())).unwrap();
    assert_eq!(
      verdict,
      ValidateCallbackResult::Invalid("User name cannot be empty".into())
    );
  }

  /// Goes red if the `FlatOp::Update` arm is removed from `validate`.
  #[test]
  fn an_organization_update_the_entry_op_refuses_is_refused_on_the_op_the_original_receives() {
    set_zome_types(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN);
    let verdict = validate(update_op_for_the_original(ORGANIZATION, nameless_organization())).unwrap();
    assert_eq!(
      verdict,
      ValidateCallbackResult::Invalid("An organisation needs a name".into())
    );
  }
}

/// The delete rules, for both ops a delete makes: the record op its own
/// authority checks and the delete op the original's authorities receive.
/// Users are never deleted; a Removal is a record and is never deleted; an
/// organisation's delete is the coordinator's check.
fn validate_delete(action: &TypedAction<DeleteData>) -> ExternResult<ValidateCallbackResult> {
  let original_record = must_get_valid_record(action.deletes_address.clone())?;
  let original_action =
    match TypedAction::<EntryCreationData>::try_from(original_record.action().clone()) {
      Ok(original_action) => original_action,
      Err(_) => return invalid(CommonValidationError::DeleteOfNonCreation),
    };
  let app_entry_type = match original_action.entry_type() {
    EntryType::App(app_entry_type) => app_entry_type,
    _ => return Ok(ValidateCallbackResult::Valid),
  };
  let entry = match original_record.entry().as_option() {
    Some(entry) => entry,
    None if original_action.entry_type().visibility().is_public() => {
      return invalid(CommonValidationError::DeletedPublicEntryMissing);
    }
    None => return Ok(ValidateCallbackResult::Valid),
  };
  match EntryTypes::deserialize_from_type(*app_entry_type.zome_index, app_entry_type.entry_index, entry)? {
    Some(EntryTypes::User(_)) => invalid(UserValidationError::DeleteRefused),
    // Only its creator deletes an organisation (withdrawing a proposal). Validation
    // cannot see an approval, so an approved organisation's creator could still
    // delete it with a modified client; closing replaces deleting in step 4.
    Some(EntryTypes::Organization(_)) if action.author() == original_action.author() => {
      Ok(ValidateCallbackResult::Valid)
    }
    Some(EntryTypes::Organization(_)) => invalid(OrganizationValidationError::DeleteNotByCreator),
    Some(EntryTypes::Removal(_)) => invalid(OrganizationValidationError::RemovalIsARecord),
    None => invalid(CommonValidationError::UnknownAppEntry),
  }
}
