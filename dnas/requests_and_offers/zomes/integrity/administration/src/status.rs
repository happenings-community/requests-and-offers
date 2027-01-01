use std::str::FromStr;

use chrono::Duration;
use hdi::prelude::*;
use utils::{
  errors::{invalid, StatusValidationError},
  grants::{check_act, Ability},
};

/// Canonical set of status type discriminants used to validate `Status.status_type` strings.
///
/// The `Status` entry stores its type as a plain `String` for serialization compatibility,
/// so this enum is used only for parsing and validation — it is not stored on the DHT.
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub enum StatusType {
  Pending,
  Accepted,
  Rejected,
  Archived,
  SuspendedIndefinitely,
  SuspendedTemporarily,
}

impl FromStr for StatusType {
  type Err = String;

  fn from_str(s: &str) -> Result<Self, Self::Err> {
    match s {
      "pending" => Ok(Self::Pending),
      "accepted" => Ok(Self::Accepted),
      "rejected" => Ok(Self::Rejected),
      "archived" => Ok(Self::Archived),
      "suspended indefinitely" => Ok(Self::SuspendedIndefinitely),
      "suspended temporarily" => Ok(Self::SuspendedTemporarily),
      _ => Err(StatusValidationError::InvalidStatusType(s.to_string()).to_string()),
    }
  }
}

/// An HDK entry representing the moderation/lifecycle status of any entity in the network.
///
/// The `status_type` field holds a human-readable string corresponding to one of the
/// [`StatusType`] variants (e.g., `"pending"`, `"accepted"`, `"suspended temporarily"`).
/// It is stored as a `String` rather than the enum to keep the entry schema stable across
/// upgrades without requiring migrations.
///
/// ## Fields
/// - `status_type` — One of the canonical status strings defined in [`StatusType`].
/// - `reason` — Required for any `suspended*` status; `None` for all other states.
/// - `suspended_until` — when a temporary suspension ends, a Holochain timestamp (microseconds),
///   so validation can check it and a reader never parses text. Only present for
///   `"suspended temporarily"`, and it must be after the moment the status is written.
/// - `grant` — the admin or steward grant the change rests on, or, for a coordinator
///   closing their organisation, their Dissolve grant for it. Absent only on the
///   `"pending"` status an entity's own author writes at creation.
/// - `entity` — the original record of the user or organisation this status belongs
///   to. Set by the coordinator zome, never by the client, and the same on every
///   revision, so a grant scoped to one organisation can be checked against it.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Status {
  pub status_type: String,
  pub reason: Option<String>,
  pub suspended_until: Option<Timestamp>,
  #[serde(default)]
  pub grant: Option<ActionHash>,
  #[serde(default)]
  pub entity: Option<ActionHash>,
}

impl Status {
  /// Creates a `Status` in the `"pending"` state — the initial state for all new entities.
  pub fn pending() -> Self {
    Self {
      status_type: "pending".to_string(),
      reason: None,
      suspended_until: None,
      grant: None,
      entity: None,
    }
  }

  /// Creates a `Status` in the `"accepted"` state.
  pub fn accept() -> Self {
    Self {
      status_type: "accepted".to_string(),
      reason: None,
      suspended_until: None,
      grant: None,
      entity: None,
    }
  }

  /// Creates a `Status` in the `"rejected"` state.
  pub fn reject() -> Self {
    Self {
      status_type: "rejected".to_string(),
      reason: None,
      suspended_until: None,
      grant: None,
      entity: None,
    }
  }

  /// Creates a `Status` in the `"archived"` state.
  pub fn archive() -> Self {
    Self {
      status_type: "archived".to_string(),
      reason: None,
      suspended_until: None,
      grant: None,
      entity: None,
    }
  }

  /// Creates a `Status` in a suspended state.
  ///
  /// - If `time` is `None`, the status is `"suspended indefinitely"` with no expiry.
  /// - If `time` is `Some((duration, now))`, the status is `"suspended temporarily"` and
  ///   `suspended_until` is set to `now + duration`.
  ///
  /// A `reason` must be provided and will be stored in both suspension variants.
  pub fn suspend(reason: &str, time: Option<(Duration, &Timestamp)>) -> Self {
    if time.is_some() {
      let duration = time.unwrap().0.num_microseconds().unwrap_or(0);
      let now = time.unwrap().1.as_micros();

      return Self {
        status_type: "suspended temporarily".to_string(),
        reason: Some(reason.to_string()),
        suspended_until: Some(Timestamp::from_micros(now.saturating_add(duration))),
        grant: None,
        entity: None,
      };
    }

    Self {
      status_type: "suspended indefinitely".to_string(),
      reason: Some(reason.to_string()),
      suspended_until: None,
      grant: None,
      entity: None,
    }
  }

  /// Mutates `self` into a suspended state in-place.
  ///
  /// Follows the same `time = None` → indefinite / `time = Some(...)` → temporary logic as
  /// [`Self::suspend`], but updates the existing instance rather than constructing a new one.
  pub fn mut_suspend(&mut self, reason: &str, time: Option<(Duration, &Timestamp)>) {
    if time.is_some() {
      let duration = time.unwrap().0.num_microseconds().unwrap_or(0);
      let now = time.unwrap().1.as_micros();

      self.status_type = "suspended temporarily".to_string();
      self.reason = Some(reason.to_string());
      self.suspended_until = Some(Timestamp::from_micros(now.saturating_add(duration)));
    } else {
      self.status_type = "suspended indefinitely".to_string();
      self.reason = Some(reason.to_string());
      self.suspended_until = None;
    }
  }

  /// Transitions `self` back to `"accepted"` and clears `reason` and `suspended_until`.
  ///
  /// Returns the updated `Status` value (cloned from `self`).
  pub fn unsuspend(&mut self) -> Self {
    self.status_type = "accepted".to_string();
    self.reason = None;
    self.suspended_until = None;

    self.to_owned()
  }

  /// Returns the remaining suspension duration relative to `now`, or `None` if the status
  /// has no `suspended_until` timestamp (i.e., is not a temporary suspension).
  ///
  /// A typed timestamp, so there is nothing to parse: the text this replaced was read
  /// with an `unwrap`, and a malformed value made every later read of the status fail.
  pub fn get_suspension_time_remaining(&self, now: &Timestamp) -> Option<Duration> {
    let until = self.suspended_until?;
    Some(Duration::microseconds(
      until
        .checked_difference_signed(now)
        .unwrap_or_default()
        .num_microseconds()?,
    ))
  }

  /// Unsuspends `self` once the suspension's time has run out, and not before.
  ///
  /// Returns `true` if the entity was unsuspended, or `false` if any suspension time
  /// remains. For indefinitely suspended entities (no `suspended_until`), this always
  /// returns `false`.
  pub fn unsuspend_if_time_passed(&mut self, now: &Timestamp) -> bool {
    if let Some(time) = self.get_suspension_time_remaining(now) {
      if time <= Duration::zero() {
        self.unsuspend();
        return true;
      }
    }
    false
  }
}

/// Validates that a `Status` entry conforms to the zome's business rules.
///
/// Enforces eight rules:
/// 1. `status_type` must match a known [`StatusType`] discriminant string.
/// 2. Any `suspended*` status must include a non-`None` `reason`.
/// 3. `"suspended temporarily"` must have a `suspended_until` timestamp.
/// 4. `"suspended indefinitely"` must NOT have a `suspended_until` timestamp.
/// 5. A `suspended_until` ends after `at`, the moment the action writing it was made.
/// 6. A status names its entity, and keeps it on every revision. An entity's first
///    `"pending"` status is written by the entity's own author.
/// 7. A status change is a role act: every update, and any created status other than
///    `"pending"`, carries an admin or steward grant held by its author. The one
///    exception is a coordinator closing their organisation (ruling 60): a move from
///    `"accepted"` to `"archived"` on a Dissolve grant for that organisation.
///    Reopening it, like every other change, needs ChangeStatus.
/// 8. Nobody accepts their own profile or gives it a temporary suspension (which
///    lapses into accepted): only someone else raises a profile. The one exception
///    is the network's first administrator, accepting themselves on the root grant.
///    The profile's own author is what validation can see; another device of the
///    same person is inside the revocation limit (`validation.md`).
pub fn validate_status(
  status: Status,
  author: &AgentPubKey,
  replaces: Option<&ActionHash>,
  at: Timestamp,
) -> ExternResult<ValidateCallbackResult> {
  if StatusType::from_str(&status.status_type).is_err() {
    return invalid(StatusValidationError::InvalidStatusType(
      status.status_type.to_string(),
    ));
  }

  if status.status_type.starts_with("suspended") && status.reason.is_none() {
    return invalid(StatusValidationError::SuspendedWithoutReason);
  }

  if status.status_type == "suspended temporarily" && status.suspended_until.is_none() {
    return invalid(StatusValidationError::TemporarySuspensionWithoutTimestamp);
  }

  if status.status_type == "suspended indefinitely" && status.suspended_until.is_some() {
    return invalid(StatusValidationError::IndefiniteSuspensionWithTimestamp);
  }

  // Measured from the writing action's own timestamp, never the clock, so every
  // validator gives the same verdict.
  if let Some(until) = status.suspended_until {
    if until <= at {
      return invalid(StatusValidationError::SuspensionEndsBeforeWritten);
    }
  }

  let Some(entity) = status.entity.clone() else {
    return invalid(StatusValidationError::EntityMissing);
  };

  if let Some(previous) = replaces {
    let replaced: Option<Status> = must_get_valid_record(previous.clone())?.entry().to_app_option().ok().flatten();
    let Some(replaced) = replaced else {
      return invalid(StatusValidationError::EntityChanged);
    };
    if replaced.entity.as_ref() != Some(&entity) {
      return invalid(StatusValidationError::EntityChanged);
    }
    // A coordinator closing their organisation, while it is accepted.
    if status.status_type == "archived"
      && replaced.status_type == "accepted"
      && check_act(&status.grant, author, &Ability::Dissolve, &Some(entity.clone()))?.is_ok()
    {
      return Ok(ValidateCallbackResult::Valid);
    }
  } else if status.status_type == "pending" {
    if must_get_valid_record(entity)?.action().author() != author {
      return invalid(StatusValidationError::PendingForAnothersEntity);
    }
    return Ok(ValidateCallbackResult::Valid);
  }

  if let Err(reason) = check_act(&status.grant, author, &Ability::ChangeStatus, &None)? {
    return invalid(StatusValidationError::ChangeIsRoleAct(reason.to_string()));
  }

  if matches!(status.status_type.as_str(), "accepted" | "suspended temporarily") {
    let profile = must_get_valid_record(entity)?;
    if profile.action().author() == author && utils::grants::is_user_record(profile.action())? {
      let on_root = match &status.grant {
        Some(grant) => utils::grants::is_root_grant(grant)?,
        None => false,
      };
      if !on_root {
        return invalid(StatusValidationError::OwnProfileRaised);
      }
    }
  }

  Ok(ValidateCallbackResult::Valid)
}

/// An `EntityStatus` link is written once, from an entity to the first record of its
/// status chain, and never moved: a status change is a revision on that chain
/// (`StatusUpdates`), and readers take the newest revision. So the link must point at a
/// status's first record, start at the entity that status names, and be written by the
/// status's author.
pub fn validate_create_link_entity_status(
  link_author: &AgentPubKey,
  base_address: &AnyLinkableHash,
  target_address: &AnyLinkableHash,
) -> ExternResult<ValidateCallbackResult> {
  let Some(status_hash) = target_address.clone().into_action_hash() else {
    return invalid(StatusValidationError::EntityStatusLinkTarget);
  };
  let record = must_get_valid_record(status_hash)?;
  let Some(status) = record.entry().to_app_option::<Status>().ok().flatten() else {
    return invalid(StatusValidationError::EntityStatusLinkTarget);
  };
  if !matches!(record.action().data, ActionData::Create(_)) {
    return invalid(StatusValidationError::EntityStatusLinkNotRoot);
  }
  if status.entity.map(AnyLinkableHash::from).as_ref() != Some(base_address) {
    return invalid(StatusValidationError::EntityStatusLinkOtherEntity);
  }
  if record.action().author() != link_author {
    return invalid(StatusValidationError::EntityStatusLinkAuthor);
  }
  Ok(ValidateCallbackResult::Valid)
}

/// An `AllStatuses` link indexes a status chain by its first record.
pub fn validate_create_link_all_statuses(target_address: &AnyLinkableHash) -> ExternResult<ValidateCallbackResult> {
  let Some(status_hash) = target_address.clone().into_action_hash() else {
    return invalid(StatusValidationError::AllStatusesLinkTarget);
  };
  let record = must_get_valid_record(status_hash)?;
  let is_status = record.entry().to_app_option::<Status>().ok().flatten().is_some();
  if !is_status || !matches!(record.action().data, ActionData::Create(_)) {
    return invalid(StatusValidationError::AllStatusesLinkTarget);
  }
  Ok(ValidateCallbackResult::Valid)
}

/// An `AcceptedEntity` link records that an entity was accepted, so it carries the admin
/// or steward grant of the agent who wrote it, in its tag, and points at an entity's
/// original record. It is never tombstoned, and readers ask each entity's status, so a
/// target that is no entity would sit in the index for good.
pub fn validate_create_link_accepted_entity(
  link_author: &AgentPubKey,
  target_address: &AnyLinkableHash,
  tag: &LinkTag,
) -> ExternResult<ValidateCallbackResult> {
  let Some(entity) = target_address.clone().into_action_hash() else {
    return invalid(StatusValidationError::AcceptedIndexTarget);
  };
  let record = must_get_valid_record(entity)?;
  if !matches!(record.action().data, ActionData::Create(_)) || record.entry().as_option().is_none() {
    return invalid(StatusValidationError::AcceptedIndexTarget);
  }
  let grant = utils::grants::grant_from_tag(tag).ok();
  match check_act(&grant, link_author, &Ability::ChangeStatus, &None)? {
    Ok(_) => Ok(ValidateCallbackResult::Valid),
    Err(reason) => invalid(StatusValidationError::AcceptedIndexWithoutGrant(reason.to_string())),
  }
}

/// Validates a `Status` delete — always returns `Invalid`.
///
/// Status entries are append-only; deletion is not permitted. Use
/// `update_entity_status` in the coordinator to transition to a terminal state.
pub fn validate_delete_status(
  _action: Delete,
  _original_action: TypedAction<EntryCreationData>,
  _original_status: Status,
) -> ExternResult<ValidateCallbackResult> {
  invalid(StatusValidationError::DeleteRefused)
}

/// Validates a `StatusUpdates` link creation by asserting both base and target resolve to
/// valid `Status` entries. This ensures the update chain only links status-to-status.
pub fn validate_create_link_status_updates(
  action: TypedAction<CreateLinkData>,
  base_address: AnyLinkableHash,
  target_address: AnyLinkableHash,
  _tag: LinkTag,
) -> ExternResult<ValidateCallbackResult> {
  // The base is a status chain's first record and the target a revision on that same
  // chain. Readers take the newest revision as the entity's status, so a link to any
  // other status (another entity's acceptance) would otherwise become its status. A
  // revision keeps its entity and needs a grant (`validate_status`).
  let verdict = utils::listing_authority::check_update_link(&base_address, &target_address, "StatusUpdates", "a status")?;
  if !matches!(verdict, ValidateCallbackResult::Valid) {
    return Ok(verdict);
  }
  // Written by the revision's author, as the app writes a revision and its link in one
  // call: nobody else can relink a revision, so a chain's links stay few.
  let Some(target) = target_address.into_action_hash() else {
    return invalid(utils::errors::CommonValidationError::UpdatesLinkAuthor("StatusUpdates".into()));
  };
  if must_get_valid_record(target)?.action().author() != action.author() {
    return invalid(utils::errors::CommonValidationError::UpdatesLinkAuthor("StatusUpdates".into()));
  }
  Ok(ValidateCallbackResult::Valid)
}

/// Validates a `StatusUpdates` link deletion — always returns `Invalid`.
///
/// The status update chain is immutable; links cannot be removed once created.
pub fn validate_delete_link_status_updates(
  _action: TypedAction<DeleteLinkData>,
  _original_action: TypedAction<CreateLinkData>,
  _base: AnyLinkableHash,
  _target: AnyLinkableHash,
  _tag: LinkTag,
) -> ExternResult<ValidateCallbackResult> {
  invalid(StatusValidationError::UpdatesLinkDeleteRefused)
}
