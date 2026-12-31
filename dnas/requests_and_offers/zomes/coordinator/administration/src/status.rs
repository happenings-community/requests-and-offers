use administration_integrity::*;
use chrono::Duration;
use hdk::prelude::*;
use status::*;
use utils::{
  errors::{CommonError, StatusError},
  find_original_action_hash, get_all_revisions_for_entry,
  grants::{grant_tag, Ability, Authority, Role},
  resolve_chain_root, EntityActionHash, OriginalActionHash, PreviousActionHash,
};

use crate::{
  external_calls::{get_agent_user, get_user_agents, register_approved_coordinator, ApprovedCoordinatorInput},
  grants::{live_grants_of, require, revoke_all, was_ever_granted, write_grant},
};

/// Creates the initial `Status` entry (always `"pending"`) for the entity identified by
/// `input.entity_original_action_hash`.
///
/// Guards against duplicate status creation: returns `Err(StatusError::AlreadyStatus)` if
/// an `EntityStatus` link already exists for the resolved original action hash.
///
/// On success, creates:
/// - A `Status` entry in state `"pending"`.
/// - An `AllStatuses` link from `"{entity}.status"` path → status action hash.
/// - An `EntityStatus` link from entity original action hash → status action hash.
#[hdk_extern]
pub fn create_status(input: EntityActionHash) -> ExternResult<Record> {
  // Resolve the original action hash in case we received an updated action hash
  let resolved_original_action_hash =
    find_original_action_hash(input.entity_original_action_hash.0.clone())?;

  let link_type_filter = LinkTypes::EntityStatus
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(resolved_original_action_hash.0.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  if !links.is_empty() {
    return Err(StatusError::AlreadyStatus.into());
  }

  // The status names its entity, which validation checks was written by the same
  // author, and keeps on every revision.
  let status_hash = create_entry(&EntryTypes::Status(Status {
    entity: Some(resolved_original_action_hash.0.clone()),
    ..Status::pending()
  }))?;
  let record = get(status_hash.clone(), GetOptions::default())?
    .ok_or(CommonError::RecordNotFound("status".to_string()))?;

  let path = Path::from(format!("{}.status", input.entity));
  create_link(
    path.path_entry_hash()?,
    status_hash.clone(),
    LinkTypes::AllStatuses,
    (),
  )?;

  create_link(
    resolved_original_action_hash,
    status_hash,
    LinkTypes::EntityStatus,
    (),
  )?;

  Ok(record)
}

/// Returns the `EntityStatus` link for the given entity's original action hash.
///
/// Returns `Err(CommonError::LinkNotFound)` if no status link exists yet.
#[hdk_extern]
fn get_entity_status_link(input: EntityActionHash) -> ExternResult<Link> {
  let link_type_filter = LinkTypes::EntityStatus
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(
      input.entity_original_action_hash.0.clone(),
      link_type_filter,
    ),
    GetStrategy::Network,
  )?;

  // The link to the entity's status chain, chosen as every reader chooses it.
  let root = status_root_of(&input.entity_original_action_hash.0, links.clone(), None)?
    .ok_or(CommonError::LinkNotFound("status".to_string()))?;
  links
    .into_iter()
    .find(|link| link.target == root.clone().into())
    .ok_or(CommonError::LinkNotFound("status".to_string()).into())
}

/// Returns the most recent `Status` record for the given original status action hash.
///
/// The status in effect: the newest revision of its chain that counts (`status_record_at`).
/// Returns `Ok(None)` if no status record exists (the hash is already the
/// latest, or no updates were ever made).
#[hdk_extern]
pub fn get_latest_status_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>> {
  // A client may hold a revision: the update links hang off the chain root, and from a
  // revision none are found, so the revision came back as if it were the latest (#229).
  latest_status_record(resolve_chain_root(original_action_hash))
}

/// The status in effect: the newest revision of the status chain `original_action_hash`
/// belongs to that counts (ruling 61), by when each revision was written. Not by which
/// link is newest: a link's own timestamp says nothing about which status is current.
/// `StatusUpdates` links only ever point at revisions of this chain (validation).
fn latest_status_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>> {
  status_record_at(original_action_hash, None)
}

/// The revision of a status chain in effect at `at` (or now, for `None`): of those
/// written by then, the newest that counts. A revision counts only if its author
/// counted just before writing it, on the grant it carries: not revoked, consented to,
/// and its holder (and organisation) accepted then. So a status written by an
/// administrator since removed or suspended counts for nothing, and a suspended
/// administrator cannot write themselves back to accepted.
///
/// Each revision is judged strictly before its own timestamp, and every question asked
/// while judging it (standing, and consent up the chain of invitations, which is clamped
/// to that moment) is about an earlier moment: so the walk never comes back to the
/// revision it is judging, and it ends.
pub(crate) fn status_record_at(original_action_hash: ActionHash, at: Option<Timestamp>) -> ExternResult<Option<Record>> {
  let root = resolve_chain_root(original_action_hash.clone());
  let mut revisions = get_all_revisions_for_status(root.clone())?;
  if revisions.is_empty() {
    return get(original_action_hash, GetOptions::default());
  }
  // The one revision that counts without prior standing: the earliest on the chain
  // that is its own profile's holder accepting themselves on a root grant they hold
  // (the network's first administrator, seated). Found before the time filter, so it
  // is the same whatever moment is asked about; any later self-acceptance, by that
  // person or another of their devices, is judged as everyone's is. Nobody else can
  // write one that qualifies, however they date it: it must be on their own profile.
  let mut by_time: Vec<&Record> = revisions.iter().filter(|record| record.action_address() != &root).collect();
  by_time.sort_by_key(|record| record.action().timestamp());
  let mut seat = None;
  for record in by_time {
    let Some(status) = record.entry().to_app_option::<Status>().ok().flatten() else { continue };
    let Some(grant) = status.grant.as_ref() else { continue };
    let before = Timestamp::from_micros(record.action().timestamp().as_micros().saturating_sub(1));
    if crate::grants::seats_itself(grant, record.action().author(), &status, before)? {
      seat = Some(record.action_address().clone());
      break;
    }
  }
  revisions.retain(|record| at.is_none_or(|at| record.action().timestamp() <= at));
  revisions.sort_by_key(|record| std::cmp::Reverse(record.action().timestamp()));
  for record in revisions {
    let is_seat = seat.as_ref() == Some(record.action_address());
    let counts = if record.action_address() == &root {
      root_counts(&record)?
    } else {
      revision_counts(&record, is_seat)?
    };
    if counts {
      return Ok(Some(record));
    }
  }
  Ok(None)
}

/// Whether a chain's first record counts. A "pending" one always does: validation lets
/// only the entity's own author write it. Any other first record is a decision, and
/// counts as a revision would (an administrator's, on a grant that counted).
fn root_counts(record: &Record) -> ExternResult<bool> {
  let status: Option<Status> = record.entry().to_app_option().ok().flatten();
  match status {
    Some(status) if status.status_type == "pending" => Ok(true),
    Some(_) => revision_counts(record, false),
    None => Ok(false),
  }
}

std::thread_local! {
  /// Within one judgement, each revision is judged once: a verdict depends only on the
  /// revision (its author, grant and timestamp), and the same ancestors are asked about
  /// again and again up the chains of acceptance. A revision being judged reads as not
  /// counting to anything it asks, which guards against any cycle. Cleared when the
  /// outermost judgement ends.
  static JUDGED: std::cell::RefCell<std::collections::HashMap<ActionHash, bool>> = Default::default();
  static DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Whether a status revision counts: its author counted, on the grant it carries, just
/// before writing it (ruling 61); or it is the network's first administrator accepting
/// their own profile on their root grant, as the earliest such acceptance on that
/// profile, which is how a network starts (they are the root of trust:
/// `add_administrator`).
fn revision_counts(record: &Record, is_seat: bool) -> ExternResult<bool> {
  let hash = record.action_address().clone();
  if let Some(verdict) = JUDGED.with(|judged| judged.borrow().get(&hash).copied()) {
    return Ok(verdict);
  }
  JUDGED.with(|judged| judged.borrow_mut().insert(hash.clone(), false));
  DEPTH.with(|depth| depth.set(depth.get() + 1));
  let verdict = judge(record, is_seat);
  let outermost = DEPTH.with(|depth| {
    depth.set(depth.get() - 1);
    depth.get() == 0
  });
  match verdict {
    Ok(counts) if !outermost => {
      JUDGED.with(|judged| judged.borrow_mut().insert(hash, counts));
      Ok(counts)
    }
    other => {
      if outermost {
        JUDGED.with(|judged| judged.borrow_mut().clear());
      } else {
        JUDGED.with(|judged| judged.borrow_mut().remove(&hash));
      }
      other
    }
  }
}

fn judge(record: &Record, is_seat: bool) -> ExternResult<bool> {
  let Some(status) = record.entry().to_app_option::<Status>().ok().flatten() else {
    return Ok(false);
  };
  let Some(grant) = status.grant.as_ref() else {
    return Ok(false);
  };
  let author = record.action().author();
  let written = record.action().timestamp();
  let just_before = Timestamp::from_micros(written.as_micros().saturating_sub(1));
  if is_seat {
    return Ok(true);
  }
  crate::grants::counted_at(grant, author, just_before)
}

/// Returns the deserialized [`Status`] value of the latest revision for the given original
/// status action hash, or `Ok(None)` if the record has no app entry.
#[hdk_extern]
pub fn get_latest_status(original_action_hash: ActionHash) -> ExternResult<Option<Status>> {
  status_of(get_latest_status_record(original_action_hash)?)
}

/// The `Status` in a status record, for `get_latest_status` and the internal readers.
fn status_of(latest_status_record: Option<Record>) -> ExternResult<Option<Status>> {
  let latest_status_option: Option<Status> = latest_status_record
    .ok_or(CommonError::RecordNotFound("status".to_string()))?
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?;

  Ok(latest_status_option)
}

/// Returns the latest `Status` record for the entity identified by `input`, resolving
/// its status via the `EntityStatus` link.
///
/// Automatically resolves updated action hashes to the original action hash before querying.
/// Returns `Ok(None)` if the entity has no status link yet.
#[hdk_extern]
pub fn get_latest_status_record_for_entity(
  input: EntityActionHash,
) -> ExternResult<Option<Record>> {
  match status_chain_root(&input, None)? {
    Some(root) => latest_status_record(root),
    None => Ok(None),
  }
}

/// The first record of the entity's status chain, or none if it has no status yet. With
/// `at`, as things stood then: only first records written by then are considered, so a
/// reader judging an earlier moment never asks about a later one.
pub(crate) fn status_chain_root(input: &EntityActionHash, at: Option<Timestamp>) -> ExternResult<Option<ActionHash>> {
  // Resolve the original action hash in case we received an updated action hash
  let resolved_original_action_hash =
    find_original_action_hash(input.entity_original_action_hash.0.clone())?;

  let link_type_filter = LinkTypes::EntityStatus
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(
    LinkQuery::new(resolved_original_action_hash.0.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  status_root_of(&resolved_original_action_hash.0, links, at)
}

/// Of an entity's `EntityStatus` links, the status chain it belongs to: the earliest
/// first record that names it. Validation lets each link point only at a status's
/// first record naming this entity, written by the link's author; but the entity's
/// author could start a second chain (a fresh "pending"), so the first one written
/// stands.
fn status_root_of(entity: &ActionHash, links: Vec<Link>, at: Option<Timestamp>) -> ExternResult<Option<ActionHash>> {
  let mut roots = Vec::new();
  for link in links {
    let Some(hash) = link.target.into_action_hash() else { continue };
    let Some(record) = get(hash.clone(), GetOptions::default())? else { continue };
    let names_it = record
      .entry()
      .to_app_option::<Status>()
      .ok()
      .flatten()
      .is_some_and(|status| status.entity.as_ref() == Some(entity));
    let in_time = at.is_none_or(|at| record.action().timestamp() <= at);
    if names_it && in_time && matches!(record.action().data, ActionData::Create(_)) {
      roots.push((record.action().timestamp(), hash, record));
    }
  }
  // The earliest that counts: a "pending" one, written by the entity's author, or a
  // decision on a grant that counted. A first record forged on a grant that no longer
  // counted, however early it is dated, is passed over.
  roots.sort_by_key(|(at, _, _)| *at);
  for (_, hash, record) in roots {
    if root_counts(&record)? {
      return Ok(Some(hash));
    }
  }
  Ok(None)
}

/// Returns the deserialized latest [`Status`] value for the entity identified by `input`.
///
/// Resolves updated action hashes to the original before querying. Returns `Ok(None)` if
/// the entity has no status link yet.
#[hdk_extern]
pub fn get_latest_status_for_entity(input: EntityActionHash) -> ExternResult<Option<Status>> {
  match get_latest_status_record_for_entity(input)? {
    Some(record) => status_of(Some(record)),
    None => Ok(None),
  }
}

/// Creates an `AcceptedEntity` link from `"{entity}.status.accepted"` path → entity original
/// action hash, registering the entity in the accepted-entity index. The link carries the
/// caller's admin or steward grant in its tag: the index is a role act.
#[hdk_extern]
pub fn create_accepted_entity_link(input: EntityActionHash) -> ExternResult<bool> {
  let grant = require(Ability::ChangeStatus, None)?;
  let path = Path::from(format!("{}.status.accepted", input.entity));
  create_link(
    path.path_entry_hash()?,
    input.entity_original_action_hash,
    LinkTypes::AcceptedEntity,
    grant_tag(&grant),
  )?;
  Ok(true)
}

/// Every `AcceptedEntity` link anchored to `"{entity}.status.accepted"`, accepted or not
/// now. The index records that an entity was accepted; it is never tombstoned.
fn accepted_index(entity: &str) -> ExternResult<Vec<Link>> {
  let path = Path::from(format!("{}.status.accepted", entity));
  let link_type_filter = LinkTypes::AcceptedEntity
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  get_links(
    LinkQuery::new(path.path_entry_hash()?, link_type_filter),
    GetStrategy::Network,
  )
}

/// The entities of a type accepted now: one `AcceptedEntity` link each, for those whose
/// status is accepted. The index holds every entity ever accepted, so each is asked.
#[hdk_extern]
pub fn get_accepted_entities(entity: String) -> ExternResult<Vec<Link>> {
  let mut seen = std::collections::HashSet::new();
  let mut accepted = Vec::new();
  for link in accepted_index(&entity)? {
    let Some(hash) = link.target.clone().into_action_hash() else { continue };
    if !seen.insert(hash.clone()) {
      continue;
    }
    let input = EntityActionHash { entity: entity.clone(), entity_original_action_hash: OriginalActionHash(hash) };
    // One whose status can't be read here (not arrived yet, or no entity at all) is
    // left out, rather than failing the list: the index is never tombstoned.
    if check_if_entity_is_accepted(input).unwrap_or(false) {
      accepted.push(link);
    }
  }
  Ok(accepted)
}

/// Returns `true` if the entity identified by `input.entity_original_action_hash` appears
/// in the `AcceptedEntity` index for `input.entity`.
///
/// Asks the entity's status, not the index: the index records that an entity was once
/// accepted, and is never tombstoned.
#[hdk_extern]
pub fn check_if_entity_is_accepted(input: EntityActionHash) -> ExternResult<bool> {
  let status: Option<Status> =
    get_latest_status_record_for_entity(input)?.and_then(|record| record.entry().to_app_option().ok().flatten());
  Ok(status.is_some_and(|status| status.status_type == "accepted"))
}

/// Returns all historical `Status` revisions for the given original status action hash,
/// ordered by their position in the `StatusUpdates` link chain.
#[hdk_extern]
pub fn get_all_revisions_for_status(original_status_hash: ActionHash) -> ExternResult<Vec<Record>> {
  // get_all_revisions_for_entry resolves any hash in the chain to its root.
  let records = get_all_revisions_for_entry(
    OriginalActionHash(original_status_hash),
    LinkTypes::StatusUpdates,
  )?;

  Ok(records)
}

/// Input for status update operations that do not include a `new_status` field.
///
/// Used by unsuspend and time-check operations where the new status is computed
/// internally rather than supplied by the caller.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct UpdateInput {
  /// String identifier for the entity type (e.g., `"user"`, `"offer"`).
  pub entity: String,
  /// Original action hash of the entity whose status is being updated.
  pub entity_original_action_hash: OriginalActionHash,
  /// Original action hash of the entity's current `Status` entry.
  pub status_original_action_hash: OriginalActionHash,
  /// Action hash of the most recent `Status` revision (used as the update base).
  pub status_previous_action_hash: PreviousActionHash,
}

/// Input for `update_entity_status` and the suspend operations.
///
/// Extends [`UpdateInput`] with the `new_status` value to write.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct UpdateEntityActionHash {
  /// String identifier for the entity type (e.g., `"user"`, `"offer"`).
  pub entity: String,
  /// Original action hash of the entity whose status is being updated.
  pub entity_original_action_hash: OriginalActionHash,
  /// Original action hash of the entity's current `Status` entry.
  pub status_original_action_hash: OriginalActionHash,
  /// Action hash of the most recent `Status` revision (used as the update base).
  pub status_previous_action_hash: PreviousActionHash,
  /// The new `Status` value to write to the DHT.
  pub new_status: Status,
}

/// Updates the status of the entity identified by `input.entity_original_action_hash`.
///
/// A status change is a role act: the caller needs an admin grant (or a steward grant where
/// stewarding is present), the new
/// `Status` carries it, and its validator checks it. Returns
/// `Err(AdministrationError::Unauthorized)` otherwise.
///
/// What a change issues: accepting a member writes a member grant for
/// each of their agents, and any other status revokes it. The first approval of an
/// organisation writes its creator's coordinator grant and their member and
/// coordinator links (`approve_organization`); no other status change on an
/// organisation issues or revokes anything.
///
/// Two branches:
/// - **No existing status link** — creates a new `Status` entry plus `AllStatuses` and
///   `EntityStatus` links from scratch.
/// - **Existing status link** — updates the `Status` entry via `update_entry`, creates a
///   `StatusUpdates` link from the chain's first record to it. The `EntityStatus` link
///   stays on the first record; readers take the newest revision.
///
/// An accepted status adds the entity to the `AcceptedEntity` index once. Nothing is
/// ever removed from it: readers ask the entity's status.
#[hdk_extern]
pub fn update_entity_status(input: UpdateEntityActionHash) -> ExternResult<Record> {
  // `ChangeStatus` is answered by an admin grant, or by a steward grant on a network
  // with the stewarding module: only there can a steward grant be valid.
  let authority = require(Ability::ChangeStatus, None)?;
  write_status(input, authority)
}

/// A coordinator closes their organisation (ruling 60): its status moves from
/// accepted to archived, on their Dissolve grant for it. It stays readable, with its
/// members and history; from then its coordinators' grants no longer count (ruling
/// 59), and an administrator or steward reopens it by accepting it again.
#[hdk_extern]
pub fn close_organization(organization: ActionHash) -> ExternResult<Record> {
  let root = find_original_action_hash(organization)?;
  let entity = EntityActionHash { entity: "organizations".to_string(), entity_original_action_hash: root.clone() };
  let current = get_latest_status_record_for_entity(entity)?
    .ok_or(CommonError::RecordNotFound("status".to_string()))?;
  let status: Option<Status> = current.entry().to_app_option().ok().flatten();
  // Asked before the grant: an organisation that is not accepted counts nobody's grants
  // (ruling 59), so the grant check alone would answer "unauthorised" for a closed one.
  match status.map(|s| s.status_type).as_deref() {
    Some("accepted") => {}
    Some("archived") => return Err(StatusError::AlreadyClosed.into()),
    Some(suspended) if suspended.starts_with("suspended") => return Err(StatusError::CloseWhileSuspended.into()),
    _ => return Err(StatusError::CloseNotApproved.into()),
  }
  let authority = require(Ability::Dissolve, Some(root.0.clone()))?;
  write_status(
    UpdateEntityActionHash {
      entity: "organizations".to_string(),
      entity_original_action_hash: root,
      status_original_action_hash: OriginalActionHash(current.action_address().clone()),
      status_previous_action_hash: PreviousActionHash(current.action_address().clone()),
      new_status: Status::archive(),
    },
    authority,
  )
}

/// Writes a status change on `authority`, the grant it rests on. The entity is set
/// here from the entity's original record, never taken from the client.
pub(crate) fn write_status(input: UpdateEntityActionHash, authority: ActionHash) -> ExternResult<Record> {
  // Resolve the original action hash in case we received an updated action hash
  let resolved_original_action_hash =
    find_original_action_hash(input.entity_original_action_hash.0.clone())?;
  let mut new_status = input.new_status.clone();
  new_status.grant = Some(authority.clone());
  new_status.entity = Some(resolved_original_action_hash.0.clone());
  let accepted = new_status.status_type == "accepted";

  // A member leaving accepted loses their grants before the status is written: each
  // revocation asks whether the actor counts, and an administrator rejecting or
  // suspending their own profile stops counting once that status is on their chain.
  if input.entity == "users" && !accepted {
    // A grant counts only while its holder is accepted (ruling 59), so a profile
    // leaving accepted takes its administrator grant with it. The last counting
    // administrator is not taken: the first-administrator seat never reopens, and the
    // network would have nobody left to accept, reinstate or appoint anyone.
    let agents = get_user_agents(resolved_original_action_hash.0.clone())?;
    let live = crate::grants::live_administrators()?;
    if !live.is_empty() && live.iter().all(|holder| agents.contains(holder)) {
      return Err(StatusError::LeavesNoAdministrator.into());
    }
    revoke_member_grants(&resolved_original_action_hash.0, &new_status.status_type)?;
  }

  // Check if entity has a status link using the resolved original action hash
  let link_type_filter = LinkTypes::EntityStatus
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let entity_links = get_links(
    LinkQuery::new(resolved_original_action_hash.0.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  let action_hash: HoloHash<holo_hash::hash_type::Action>;

  if entity_links.is_empty() {
    // Entity has no status yet, create initial status
    let new_status_hash = create_entry(&EntryTypes::Status(new_status.clone()))?;
    action_hash = new_status_hash;

    // Create the path link
    let path = Path::from(format!("{}.status", input.entity));
    create_link(
      path.path_entry_hash()?,
      action_hash.clone(),
      LinkTypes::AllStatuses,
      (),
    )?;

    // Create the entity status link using the resolved original action hash
    create_link(
      resolved_original_action_hash.clone(),
      action_hash.clone(),
      LinkTypes::EntityStatus,
      (),
    )?;
  } else {
    // Entity has existing status, update it
    action_hash = update_entry(
      input.status_previous_action_hash.clone().into(),
      new_status.clone(),
    )?;

    // Anchor the StatusUpdates link at the status chain's true root. Callers pass
    // whatever they believe is "original", which may be a mid-chain revision (the
    // latest one, which is what they read back). Validation accepts a StatusUpdates
    // link only from the chain's root to a revision on it.
    //
    // Resolve from status_previous_action_hash, which update_entry has just proven
    // to exist, and propagate rather than swallow: a mid-chain anchor written on a
    // failed resolution is a permanent hole in the history, not a retryable read.
    let resolved_status_root =
      find_original_action_hash(input.status_previous_action_hash.0.clone())?;

    create_link(
      resolved_status_root,
      action_hash.clone(),
      LinkTypes::StatusUpdates,
      (),
    )?;
    // The EntityStatus link stays where it is, on the chain's first record: readers
    // take the newest revision of that chain.
  }

  // The accepted index records an entity once; readers ask its status (it is never
  // tombstoned), so leaving accepted removes nothing.
  let in_index = accepted_index(&input.entity)?
    .iter()
    .any(|link| link.target == resolved_original_action_hash.0.clone().into());
  if accepted && !in_index {
    create_accepted_entity_link(EntityActionHash {
      entity_original_action_hash: resolved_original_action_hash.clone(),
      entity: input.entity.clone(),
    })?;
  }

  match input.entity.as_str() {
    "users" => {
      if accepted {
        issue_member_grants(&resolved_original_action_hash.0, &authority)?;
      }
      // Tell the member's devices their status changed, so a waiting applicant sees
      // the decision at once rather than on their app's slow fallback check. Best
      // effort, as for invitations.
      crate::invitations::signal_status_changed(&resolved_original_action_hash.0, &action_hash);
    }
    "organizations" if accepted => {
      approve_organization(&resolved_original_action_hash.0, &authority)?;
    }
    _ => {}
  }

  let record = get(action_hash.clone(), GetOptions::default())?
    .ok_or(CommonError::RecordNotFound("status".to_string()))?;

  Ok(record)
}

/// Input for suspension operations (temporary or indefinite).
#[derive(Serialize, Deserialize, Debug)]
pub struct SuspendEntityInput {
  /// String identifier for the entity type (e.g., `"user"`, `"offer"`).
  pub entity: String,
  /// Original action hash of the entity to suspend.
  pub entity_original_action_hash: OriginalActionHash,
  /// Original action hash of the entity's current `Status` entry.
  pub status_original_action_hash: OriginalActionHash,
  /// Action hash of the most recent `Status` revision (used as the update base).
  pub status_previous_action_hash: PreviousActionHash,
  /// Human-readable reason for the suspension; stored in the `Status` entry.
  pub reason: String,
  /// Suspension duration in days. Required for temporary suspension; must be `None` for
  /// indefinite suspension (use [`suspend_entity_indefinitely`] instead).
  pub duration_in_days: Option<i64>,
}

/// Suspends the entity temporarily for `input.duration_in_days` days.
///
/// Returns `Err(StatusError::DurationInDaysNotProvided)` if `duration_in_days` is `None`, and
/// `Err(StatusError::DurationInDaysOutOfRange)` for zero, a negative number, or more days
/// than a timestamp can hold. Validation would refuse the first two anyway, with a message
/// about the end; this names the duration.
/// Delegates to [`update_entity_status`] with a `Status::suspend(reason, Some(...))` value.
#[hdk_extern]
pub fn suspend_entity_temporarily(input: SuspendEntityInput) -> ExternResult<bool> {
  let duration_in_days = match input.duration_in_days {
    Some(duration_in_days) => duration_in_days,
    None => {
      return Err(StatusError::DurationInDaysNotProvided.into());
    }
  };

  let duration = Some(duration_in_days)
    .filter(|days| *days > 0)
    .and_then(Duration::try_days)
    .ok_or(StatusError::DurationInDaysOutOfRange(duration_in_days))?;
  let now = &sys_time()?;

  let update_status_input = UpdateEntityActionHash {
    entity: input.entity,
    entity_original_action_hash: input.entity_original_action_hash,
    status_original_action_hash: input.status_original_action_hash,
    status_previous_action_hash: input.status_previous_action_hash,
    new_status: Status::suspend(input.reason.as_str(), Some((duration, now))),
  };

  Ok(update_entity_status(update_status_input).is_ok())
}

/// Suspends the entity indefinitely (no expiry date).
///
/// Delegates to [`update_entity_status`] with a `Status::suspend(reason, None)` value.
/// `input.duration_in_days` is ignored.
#[hdk_extern]
pub fn suspend_entity_indefinitely(input: SuspendEntityInput) -> ExternResult<bool> {
  let update_status_input = UpdateEntityActionHash {
    entity: input.entity,
    entity_original_action_hash: input.entity_original_action_hash,
    status_original_action_hash: input.status_original_action_hash,
    status_previous_action_hash: input.status_previous_action_hash,
    new_status: Status::suspend(input.reason.as_str(), None),
  };

  Ok(update_entity_status(update_status_input).is_ok())
}

/// Checks whether the temporary suspension on the entity has elapsed and, if so,
/// transitions it back to `"accepted"`.
///
/// Reads the entity's current status from its status chain. If the status type is
/// `"suspended temporarily"` and less than 1 hour of suspension time remains, calls
/// [`update_entity_status`] with `Status::accept()` and returns `true`. Returns `false`
/// if the entity is not temporarily suspended or if the suspension period has not yet elapsed.
#[hdk_extern]
pub fn unsuspend_entity_if_time_passed(input: UpdateInput) -> ExternResult<bool> {
  let current = get_latest_status_record_for_entity(EntityActionHash {
    entity: input.entity.clone(),
    entity_original_action_hash: input.entity_original_action_hash.clone(),
  })?
  .ok_or(CommonError::LinkNotFound("status".to_string()))?;

  let mut status = status_of(Some(current))?
    .ok_or(CommonError::EntryNotFound("status".to_string()))?;

  if status.status_type == "suspended temporarily" {
    let now = sys_time()?;
    let is_unsuspended = status.unsuspend_if_time_passed(&now);

    if !is_unsuspended {
      return Ok(false);
    }

    let update_status_input = UpdateEntityActionHash {
      entity: input.entity,
      entity_original_action_hash: input.entity_original_action_hash,
      status_original_action_hash: input.status_original_action_hash,
      status_previous_action_hash: input.status_previous_action_hash,
      new_status: status,
    };

    warn!("Status input: {:?}", update_status_input.new_status);

    update_entity_status(update_status_input)?;

    return Ok(true);
  }

  Ok(false)
}

/// Unconditionally unsuspends the entity by transitioning its status to `"accepted"`.
///
/// Unlike [`unsuspend_entity_if_time_passed`], this does not check the remaining suspension
/// duration. Use this for manual admin overrides of both temporary and indefinite suspensions.
#[hdk_extern]
pub fn unsuspend_entity(input: UpdateInput) -> ExternResult<bool> {
  let update_status_input = UpdateEntityActionHash {
    entity: input.entity,
    entity_original_action_hash: input.entity_original_action_hash,
    status_original_action_hash: input.status_original_action_hash,
    status_previous_action_hash: input.status_previous_action_hash,
    new_status: Status::accept(),
  };

  Ok(update_entity_status(update_status_input).is_ok())
}

/// Accepting a member issues a member grant to each of their agents, resting on the
/// accepter's grant. An agent who already holds one keeps it.
fn issue_member_grants(user: &ActionHash, authority: &ActionHash) -> ExternResult<()> {
  for agent in get_user_agents(user.clone())? {
    let held = live_grants_of(&agent)?
      .into_iter()
      .any(|(_, g)| g.parsed_role() == Ok(Role::Member));
    if !held {
      write_grant(
        Role::Member,
        agent,
        None,
        Authority::Grant(authority.clone()),
      )?;
    }
  }
  Ok(())
}

/// Any status other than accepted withdraws the member's grants: the app refuses their
/// writes from here on, and what they wrote while accepted stands.
fn revoke_member_grants(user: &ActionHash, status_type: &str) -> ExternResult<()> {
  for agent in get_user_agents(user.clone())? {
    revoke_all(&agent, Role::Member, &None, status_type)?;
  }
  Ok(())
}

/// Approval is what makes an organisation's creator its coordinator (Sam, 18 October):
/// the approver writes the creator's coordinator grant, resting on their own, and the
/// coordinator link that carries it.
///
/// Once only. This runs on every move to accepted, so on the return from a suspension
/// too, and a creator who has since stood down or been removed as coordinator is not
/// made one again by it: a grant for this organisation in their history, live or
/// revoked, means the first approval has already happened. Giving the role back is by
/// invitation (`invite_coordinator_to_organization`), which the person accepts.
fn approve_organization(organization: &ActionHash, authority: &ActionHash) -> ExternResult<()> {
  let record = get(organization.clone(), GetOptions::default())?
    .ok_or_else(|| CommonError::RecordNotFound("organization".to_string()))?;
  let creator = record.action().author().clone();
  let scope = Some(organization.clone());
  if was_ever_granted(&creator, Role::OrgCoordinator, &scope)? {
    return Ok(());
  }
  let user = get_agent_user(creator.clone())?
    .first()
    .and_then(|link| link.target.clone().into_action_hash())
    .ok_or_else(|| CommonError::ActionHashNotFound("user".to_string()))?;
  // The creating key, and any other agent of the same member: the role is the
  // person's, on every device they have.
  let mut holders = vec![creator.clone()];
  for agent in get_user_agents(user.clone())? {
    if agent != creator {
      holders.push(agent);
    }
  }
  for holder in holders {
    write_grant(
      Role::OrgCoordinator,
      holder,
      scope.clone(),
      Authority::Grant(authority.clone()),
    )?;
  }
  register_approved_coordinator(ApprovedCoordinatorInput {
    organization_original_action_hash: organization.clone(),
    user_original_action_hash: user,
  })?;
  Ok(())
}
