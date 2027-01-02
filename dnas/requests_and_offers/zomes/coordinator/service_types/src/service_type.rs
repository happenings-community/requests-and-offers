use hdk::prelude::*;
use service_types_integrity::{EntryTypes, LinkTypes, ServiceType};
use utils::{
  errors::{AdministrationError, CommonError, ServiceTypeError},
  grants::{can_i, require_grant, Ability},
  resolve_chain_root, GetServiceTypeForEntityInput, OriginalActionHash, PreviousActionHash,
  ServiceTypeLinkInput, UpdateServiceTypeLinksInput,
};

use crate::external_calls::{
  check_if_agent_is_administrator, check_if_entity_is_accepted, get_agent_user, get_listed_offers,
  get_listed_requests,
};

// Path anchor constants for service type status
const PENDING_SERVICE_TYPES_PATH: &str = "service_types.status.pending";
const APPROVED_SERVICE_TYPES_PATH: &str = "service_types.status.approved";
const REJECTED_SERVICE_TYPES_PATH: &str = "service_types.status.rejected";

// Helper function to get path entry hash for a status path
fn get_status_path_hash(status_path: &str) -> ExternResult<EntryHash> {
  Path::from(status_path).path_entry_hash()
}

/// Input for creating a new service type
#[derive(Serialize, Deserialize, Debug)]
pub struct ServiceTypeInput {
  pub service_type: ServiceType,
}

/// Create a new service type (admin only, automatically approved)
#[hdk_extern]
pub fn create_service_type(input: ServiceTypeInput) -> ExternResult<Record> {
  // Check if the agent is an administrator
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  // Validation reads the grant, so it is ours, never the caller's.
  let mut service_type = input.service_type;
  service_type.grant = Some(require_grant(Ability::Administer, None)?);

  // Create the service type entry
  let service_type_hash = create_entry(EntryTypes::ServiceType(service_type))?;

  // Get the created record
  let record = get(service_type_hash.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the newly created service type".to_string()),
  )?;

  // Create link from all_service_types path
  let path = Path::from("service_types");
  let path_hash = path.path_entry_hash()?;
  create_link(
    path_hash,
    service_type_hash.clone(),
    LinkTypes::AllServiceTypes,
    (),
  )?;

  // Remove from all status paths to ensure it only has one status
  remove_service_type_from_status_paths(service_type_hash.clone())?;

  // Link to approved_service_types path (admin-created service types are automatically approved)
  let approved_path_hash = get_status_path_hash(APPROVED_SERVICE_TYPES_PATH)?;
  create_link(
    approved_path_hash,
    service_type_hash.clone(),
    LinkTypes::AllServiceTypes,
    (),
  )?;

  Ok(record)
}

/// Suggest a new service type (accepted users OR administrators, pending approval)
#[hdk_extern]
pub fn suggest_service_type(input: ServiceTypeInput) -> ExternResult<Record> {
  let agent_pubkey = agent_info()?.agent_initial_pubkey;

  // Check if the agent is an administrator first
  let is_admin = check_if_agent_is_administrator(agent_pubkey.clone())?;

  if !is_admin {
    // If not an admin, check if the agent is an accepted user
    let user_action_hash = get_agent_user(agent_pubkey)?
      .first()
      .ok_or(CommonError::ActionHashNotFound("user".to_string()))?
      .target
      .clone()
      .into_action_hash()
      .ok_or(CommonError::ActionHashNotFound("user".to_string()))?;
    let is_accepted = check_if_entity_is_accepted("users".to_string(), user_action_hash)?;

    if !is_accepted {
      return Err(AdministrationError::Unauthorized.into());
    }
  }

  // Validation reads the grant, so it is ours, never the caller's: an admin
  // grant if we hold one, else a member grant.
  let mut service_type = input.service_type;
  service_type.grant = Some(match can_i(Ability::Administer, None)? {
    Some(grant) => grant,
    None => require_grant(Ability::Participate, None)?,
  });

  // Create the service type entry
  let service_type_hash = create_entry(EntryTypes::ServiceType(service_type))?;

  // Get the created record
  let record = get(service_type_hash.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the newly created service type".to_string()),
  )?;

  // Create link from all_service_types path
  let path = Path::from("service_types");
  let path_hash = path.path_entry_hash()?;
  create_link(
    path_hash,
    service_type_hash.clone(),
    LinkTypes::AllServiceTypes,
    (),
  )?;

  // Remove from all status paths to ensure it only has one status
  remove_service_type_from_status_paths(service_type_hash.clone())?;

  // Link to pending_service_types path
  let pending_path_hash = get_status_path_hash(PENDING_SERVICE_TYPES_PATH)?;
  create_link(
    pending_path_hash,
    service_type_hash.clone(),
    LinkTypes::AllServiceTypes,
    (),
  )?;

  Ok(record)
}

/// Get a service type by its action hash
#[hdk_extern]
pub fn get_service_type(service_type_hash: ActionHash) -> ExternResult<Option<Record>> {
  get(service_type_hash, GetOptions::default())
}

/// Get the latest version of a service type given the original action hash
#[hdk_extern]
pub fn get_latest_service_type_record(
  original_action_hash: ActionHash,
) -> ExternResult<Option<Record>> {
  // A client may hold a revision: the update links hang off the chain root, and from a
  // revision none are found, so the revision came back as if it were the latest (#229).
  latest_service_type_record(resolve_chain_root(original_action_hash))
}

/// The latest revision of the service type whose chain root is `original_action_hash`.
/// For the lists, whose links point at roots already, so they do not walk each chain.
fn latest_service_type_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>> {
  let link_type_filter = LinkTypes::ServiceTypeUpdates
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(
    LinkQuery::new(original_action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  let latest_link = links
    .into_iter()
    .max_by(|link_a, link_b| link_a.timestamp.cmp(&link_b.timestamp));
  let latest_action_hash = match latest_link {
    Some(link) => link
      .target
      .clone()
      .into_action_hash()
      .ok_or(CommonError::ActionHashNotFound("service_type".to_string()))?,
    None => original_action_hash.clone(),
  };
  get(latest_action_hash, GetOptions::default())
}

/// `latest_service_type_record` for a list: one batched `get_links` for the update links of
/// every chain root, then one batched `get` for the latest revisions (#635). The records come
/// back in the order of `roots`; one that is not found is left out.
fn latest_service_type_records(roots: Vec<ActionHash>) -> ExternResult<Vec<Record>> {
  let link_type_filter: LinkTypeFilter = LinkTypes::ServiceTypeUpdates
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let queries = roots
    .iter()
    .map(|root| {
      let query = LinkQuery::new(root.clone(), link_type_filter.clone());
      GetLinksInput::from_query(query, GetStrategy::Network)
    })
    .collect();
  let update_links = HDK.with(|hdk| hdk.borrow().get_links(queries))?;

  let get_input = roots
    .into_iter()
    .zip(update_links)
    .map(|(root, links)| {
      let latest = match links.into_iter().max_by_key(|link| link.timestamp) {
        Some(link) => link
          .target
          .into_action_hash()
          .ok_or(CommonError::ActionHashNotFound("service_type".to_string()))?,
        None => root,
      };
      Ok(GetInput::new(latest.into(), GetOptions::default()))
    })
    .collect::<ExternResult<Vec<_>>>()?;
  Ok(
    HDK
      .with(|hdk| hdk.borrow().get(get_input))?
      .into_iter()
      .flatten()
      .collect(),
  )
}

/// Input for updating a service type
#[derive(Serialize, Deserialize, Debug)]
pub struct UpdateServiceTypeInput {
  pub original_action_hash: OriginalActionHash,
  pub previous_action_hash: PreviousActionHash,
  pub updated_service_type: ServiceType,
}

/// Update an existing service type
#[hdk_extern]
pub fn update_service_type(input: UpdateServiceTypeInput) -> ExternResult<ActionHash> {
  // Check if the agent is an administrator
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  // Validation reads the grant, so it is ours, never the caller's.
  let mut updated_service_type = input.updated_service_type;
  updated_service_type.grant = Some(require_grant(Ability::Administer, None)?);

  // Update the service type entry
  let updated_action_hash = update_entry(input.previous_action_hash.into(), &updated_service_type)?;

  // Create a link from the original service type to the updated one. The caller's
  // "original" may itself be a revision (list surfaces hand back the latest record),
  // so anchor at the chain root or the second edit starts a rival update chain that
  // get_latest_service_type_record will never see.
  create_link(
    resolve_chain_root(input.original_action_hash.0),
    updated_action_hash.clone(),
    LinkTypes::ServiceTypeUpdates,
    (),
  )?;

  Ok(updated_action_hash)
}

/// Delete a service type
#[hdk_extern]
pub fn delete_service_type(service_type_hash: ActionHash) -> ExternResult<ActionHash> {
  // Check if the agent is an administrator
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  // Every link that has to be torn down is anchored at the chain root, and the
  // entry to tomb is the root Create, so normalize before touching either.
  let service_type_hash = resolve_chain_root(service_type_hash);

  // Remove the AllServiceTypes link
  let path = Path::from("service_types");
  let path_hash = path.path_entry_hash()?;
  let link_type_filter = LinkTypes::AllServiceTypes
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(path_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  // Find and delete the link to this service type
  for link in links {
    if let Some(target_hash) = link.target.clone().into_action_hash() {
      if target_hash == service_type_hash {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  // Remove status links (pending, approved, or rejected)
  remove_service_type_from_status_paths(service_type_hash.clone())?;

  // Delete the service type entry
  delete_entry(service_type_hash)
}

/// Get all pending service types (admin only)
#[hdk_extern]
pub fn get_pending_service_types(_: ()) -> ExternResult<Vec<Record>> {
  // Check if the agent is an administrator
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  // Get service types by status
  get_service_types_by_status(PENDING_SERVICE_TYPES_PATH)
}

/// Get all approved service types (public)
#[hdk_extern]
pub fn get_approved_service_types(_: ()) -> ExternResult<Vec<Record>> {
  get_service_types_by_status(APPROVED_SERVICE_TYPES_PATH)
}

/// Get all rejected service types (admin only)
#[hdk_extern]
pub fn get_rejected_service_types(_: ()) -> ExternResult<Vec<Record>> {
  // Check if the agent is an administrator
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  get_service_types_by_status(REJECTED_SERVICE_TYPES_PATH)
}

/// Helper function to get service types by status path
fn get_service_types_by_status(status_path: &str) -> ExternResult<Vec<Record>> {
  // Get the path hash for the status
  let path_hash = get_status_path_hash(status_path)?;

  // Get all links from the path
  let link_type_filter = LinkTypes::AllServiceTypes
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(
    LinkQuery::new(path_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  latest_service_type_records(
    links
      .into_iter()
      .filter_map(|link| link.target.into_action_hash())
      .collect(),
  )
}

/// Approve a service type from any state (admin only)
#[hdk_extern]
pub fn approve_service_type(service_type_hash: ActionHash) -> ExternResult<()> {
  // Check if the agent is an administrator
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  // Status paths are keyed by the chain root; a client holding a revision hash
  // would otherwise file this service type under a second, invisible identity.
  let service_type_hash = resolve_chain_root(service_type_hash);

  // A steward may approve a rejected suggestion, reversing an earlier refusal,
  // but approving twice is a mistake rather than a decision.
  if get_service_type_status(service_type_hash.clone())? == "approved" {
    return Err(ServiceTypeError::AlreadyApproved.into());
  }

  // Get the approved path hash
  let approved_path_hash = get_status_path_hash(APPROVED_SERVICE_TYPES_PATH)?;

  // Remove from all status paths to ensure it only has one status
  remove_service_type_from_status_paths(service_type_hash.clone())?;

  // Add to approved path
  create_link(
    approved_path_hash,
    service_type_hash,
    LinkTypes::AllServiceTypes,
    (),
  )?;

  Ok(())
}

/// Reject a pending service type (admin only)
#[hdk_extern]
pub fn reject_service_type(service_type_hash: ActionHash) -> ExternResult<()> {
  // Check if the agent is an administrator
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  // Status paths are keyed by the chain root (see approve_service_type).
  let service_type_hash = resolve_chain_root(service_type_hash);

  // Get the pending path hash
  let pending_path_hash = get_status_path_hash(PENDING_SERVICE_TYPES_PATH)?;

  // Get the rejected path hash
  let rejected_path_hash = get_status_path_hash(REJECTED_SERVICE_TYPES_PATH)?;

  // Check if the service type is in the pending path
  let link_type_filter = LinkTypes::AllServiceTypes
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let pending_links = get_links(
    LinkQuery::new(pending_path_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  let found_pending = pending_links
    .into_iter()
    .any(|link| link.target.into_action_hash() == Some(service_type_hash.clone()));

  if !found_pending {
    return Err(CommonError::InvalidData("Service type is not pending".to_string()).into());
  }

  // Remove from all status paths to ensure it only has one status
  remove_service_type_from_status_paths(service_type_hash.clone())?;

  // Create link to rejected path
  create_link(
    rejected_path_hash,
    service_type_hash,
    LinkTypes::AllServiceTypes,
    (),
  )?;

  Ok(())
}

/// Reject an approved service type (admin only)
/// This will also clean up links to requests and offers
#[hdk_extern]
pub fn reject_approved_service_type(service_type_hash: ActionHash) -> ExternResult<()> {
  // Check if the agent is an administrator
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  // Status paths are keyed by the chain root (see approve_service_type).
  let service_type_hash = resolve_chain_root(service_type_hash);

  // Get the approved path hash
  let approved_path_hash = get_status_path_hash(APPROVED_SERVICE_TYPES_PATH)?;

  // Get the rejected path hash
  let rejected_path_hash = get_status_path_hash(REJECTED_SERVICE_TYPES_PATH)?;

  // Check if the service type is in the approved path
  let link_type_filter = LinkTypes::AllServiceTypes
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let approved_links = get_links(
    LinkQuery::new(approved_path_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  let found_approved = approved_links
    .into_iter()
    .any(|link| link.target.into_action_hash() == Some(service_type_hash.clone()));

  if !found_approved {
    return Err(CommonError::InvalidData("Service type is not approved".to_string()).into());
  }

  // Remove from all status paths to ensure it only has one status
  remove_service_type_from_status_paths(service_type_hash.clone())?;

  // Create link to rejected path
  create_link(
    rejected_path_hash,
    service_type_hash.clone(),
    LinkTypes::AllServiceTypes,
    (),
  )?;

  // Clean up links to requests and offers
  // 1. Get all requests linked to this service type
  let link_type_filter = LinkTypes::ServiceTypeToRequest
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let request_links = get_links(
    LinkQuery::new(service_type_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  // 2. Remove links for each request
  for link in request_links {
    if let Some(request_hash) = link.target.clone().into_action_hash() {
      unlink_from_service_type(ServiceTypeLinkInput {
        service_type_hash: OriginalActionHash(service_type_hash.clone()),
        action_hash: OriginalActionHash(request_hash),
        entity: "request".to_string(),
      })?;
    }
  }

  // 3. Get all offers linked to this service type
  let link_type_filter = LinkTypes::ServiceTypeToOffer
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let offer_links = get_links(
    LinkQuery::new(service_type_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  // 4. Remove links for each offer
  for link in offer_links {
    if let Some(offer_hash) = link.target.clone().into_action_hash() {
      unlink_from_service_type(ServiceTypeLinkInput {
        service_type_hash: OriginalActionHash(service_type_hash.clone()),
        action_hash: OriginalActionHash(offer_hash),
        entity: "offer".to_string(),
      })?;
    }
  }

  Ok(())
}

/// Helper function to remove a service type from all status paths
fn remove_service_type_from_status_paths(service_type_hash: ActionHash) -> ExternResult<()> {
  // Get the path hashes
  let pending_path_hash = get_status_path_hash(PENDING_SERVICE_TYPES_PATH)?;
  let approved_path_hash = get_status_path_hash(APPROVED_SERVICE_TYPES_PATH)?;
  let rejected_path_hash = get_status_path_hash(REJECTED_SERVICE_TYPES_PATH)?;

  // Get links from each path
  let link_type_filter = LinkTypes::AllServiceTypes
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let pending_links = get_links(
    LinkQuery::new(pending_path_hash, link_type_filter),
    GetStrategy::Network,
  )?;
  let link_type_filter = LinkTypes::AllServiceTypes
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let approved_links = get_links(
    LinkQuery::new(approved_path_hash, link_type_filter),
    GetStrategy::Network,
  )?;
  let link_type_filter = LinkTypes::AllServiceTypes
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let rejected_links = get_links(
    LinkQuery::new(rejected_path_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  // Remove links from each path
  for link in pending_links {
    if let Some(target_hash) = link.target.clone().into_action_hash() {
      if target_hash == service_type_hash {
        delete_link(link.create_link_hash, GetOptions::default())?;
      }
    }
  }

  for link in approved_links {
    if let Some(target_hash) = link.target.clone().into_action_hash() {
      if target_hash == service_type_hash {
        delete_link(link.create_link_hash, GetOptions::default())?;
      }
    }
  }

  for link in rejected_links {
    if let Some(target_hash) = link.target.clone().into_action_hash() {
      if target_hash == service_type_hash {
        delete_link(link.create_link_hash, GetOptions::default())?;
      }
    }
  }

  Ok(())
}

/// Check if a service type is approved (for internal/cross-zome use)
#[hdk_extern]
pub fn is_service_type_approved(service_type_hash: ActionHash) -> ExternResult<bool> {
  // Resolve to the original action hash (the one the approval link actually targets)
  let original_hash = resolve_chain_root(service_type_hash);

  // Get the approved path hash
  let approved_path_hash = get_status_path_hash(APPROVED_SERVICE_TYPES_PATH)?;

  // Check if there's a link from approved path to the ORIGINAL service type hash
  let link_type_filter = LinkTypes::AllServiceTypes
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(approved_path_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  let found_approved = links
    .into_iter()
    .any(|link| link.target.into_action_hash() == Some(original_hash.clone()));

  Ok(found_approved)
}

/// Get the status of a service type (pending, approved, or rejected)
#[hdk_extern]
pub fn get_service_type_status(service_type_hash: ActionHash) -> ExternResult<String> {
  // Resolve to the original action hash (the one the status links actually target)
  let original_hash = resolve_chain_root(service_type_hash);

  // Check each status path using the original hash
  let pending_path_hash = get_status_path_hash(PENDING_SERVICE_TYPES_PATH)?;
  let approved_path_hash = get_status_path_hash(APPROVED_SERVICE_TYPES_PATH)?;
  let rejected_path_hash = get_status_path_hash(REJECTED_SERVICE_TYPES_PATH)?;

  // Check pending
  let link_type_filter = LinkTypes::AllServiceTypes
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let pending_links = get_links(
    LinkQuery::new(pending_path_hash, link_type_filter),
    GetStrategy::Network,
  )?;
  let is_pending = pending_links
    .into_iter()
    .any(|link| link.target.into_action_hash() == Some(original_hash.clone()));

  if is_pending {
    return Ok("pending".to_string());
  }

  // Check approved
  let link_type_filter = LinkTypes::AllServiceTypes
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let approved_links = get_links(
    LinkQuery::new(approved_path_hash, link_type_filter),
    GetStrategy::Network,
  )?;
  let is_approved = approved_links
    .into_iter()
    .any(|link| link.target.into_action_hash() == Some(original_hash.clone()));

  if is_approved {
    return Ok("approved".to_string());
  }

  // Check rejected
  let link_type_filter = LinkTypes::AllServiceTypes
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let rejected_links = get_links(
    LinkQuery::new(rejected_path_hash, link_type_filter),
    GetStrategy::Network,
  )?;
  let is_rejected = rejected_links
    .into_iter()
    .any(|link| link.target.into_action_hash() == Some(original_hash.clone()));

  if is_rejected {
    return Ok("rejected".to_string());
  }

  // Default to pending if not found in any status (shouldn't normally happen)
  Ok("pending".to_string())
}

/// The records the links point at. A target that reads nothing is skipped, as the offer
/// and request lists do (#233): a deleted listing's links and its records are removed by
/// different authorities, so for a while a link can outlive its record, and that one
/// listing must not fail the whole list.
fn get_records_for_service_type(links: Vec<Link>) -> ExternResult<Vec<Record>> {
  let mut records = Vec::new();
  for link in links {
    if let Some(hash) = link.target.into_action_hash() {
      if let Some(record) = get(hash, GetOptions::default())? {
        records.push(record);
      }
    }
  }
  Ok(records)
}

/// The action hashes a service type's links point at.
fn link_targets(links: Vec<Link>) -> Vec<ActionHash> {
  links
    .into_iter()
    .filter_map(|link| link.target.into_action_hash())
    .collect()
}

/// The active requests that name a service type, each as its latest revision (#633).
///
/// The requests zome owns the revision chain and the status, so it decides which link targets
/// are listed (`get_listed_requests`); this read only gathers them.
#[hdk_extern]
pub fn get_requests_for_service_type(service_type_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let link_type_filter = LinkTypes::ServiceTypeToRequest
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(
    LinkQuery::new(service_type_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  get_listed_requests(link_targets(links))
}

/// The active offers that name a service type, each as its latest revision (#633).
///
/// The offers zome owns the revision chain and the status, so it decides which link targets
/// are listed (`get_listed_offers`); this read only gathers them.
#[hdk_extern]
pub fn get_offers_for_service_type(service_type_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let link_type_filter = LinkTypes::ServiceTypeToOffer
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(
    LinkQuery::new(service_type_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  get_listed_offers(link_targets(links))
}

/// Get users linked to a service type
#[hdk_extern]
pub fn get_users_for_service_type(service_type_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let link_type_filter = LinkTypes::ServiceTypeToUser
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(
    LinkQuery::new(service_type_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  get_records_for_service_type(links)
}

#[hdk_extern]
pub fn get_service_type_for_entity(
  input: GetServiceTypeForEntityInput,
) -> ExternResult<Option<ActionHash>> {
  let link_type = match input.entity.as_str() {
    "request" => LinkTypes::ServiceTypeToRequest,
    "offer" => LinkTypes::ServiceTypeToOffer,
    "user" => LinkTypes::ServiceTypeToUser,
    _ => {
      return Err(CommonError::InvalidData("Must be request, offer, or user".to_string()).into())
    }
  };

  let link_type_filter = link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(input.original_action_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  let service_type_hash = links
    .first()
    .map(|link| link.target.clone().into_action_hash().unwrap());

  Ok(service_type_hash)
}

/// Create a bidirectional link between a service type and a request, offer, or user
#[hdk_extern]
pub fn link_to_service_type(input: ServiceTypeLinkInput) -> ExternResult<()> {
  // Canonicalise at receipt: links must anchor at the chain root regardless
  // of which revision hash the caller holds.
  let mut input = input;
  input.service_type_hash =
    OriginalActionHash(resolve_chain_root(input.service_type_hash.0.clone()));
  let (service_to_entity_link_type, entity_to_service_link_type) = match input.entity.as_str() {
    "request" => (
      LinkTypes::ServiceTypeToRequest,
      LinkTypes::RequestToServiceType,
    ),
    "offer" => (LinkTypes::ServiceTypeToOffer, LinkTypes::OfferToServiceType),
    "user" => (LinkTypes::ServiceTypeToUser, LinkTypes::UserToServiceType),
    _ => {
      return Err(CommonError::InvalidData("Must be request, offer, or user".to_string()).into())
    }
  };

  // For requests and offers, check if the service type is approved
  if input.entity == "request" || input.entity == "offer" {
    let is_approved = is_service_type_approved(input.service_type_hash.0.clone())?;
    if !is_approved {
      return Err(
        CommonError::InvalidData("Cannot link to a service type that is not approved".to_string())
          .into(),
      );
    }
  }

  // Create ServiceType -> Request/Offer link
  create_link(
    input.service_type_hash.clone(),
    input.action_hash.clone(),
    service_to_entity_link_type,
    (),
  )?;

  // Create Request/Offer -> ServiceType link
  create_link(
    input.action_hash,
    input.service_type_hash,
    entity_to_service_link_type,
    (),
  )?;

  Ok(())
}

/// Remove bidirectional links between a service type and a request, offer, or user
#[hdk_extern]
pub fn unlink_from_service_type(input: ServiceTypeLinkInput) -> ExternResult<()> {
  // Canonicalise at receipt: links must anchor at the chain root regardless
  // of which revision hash the caller holds.
  let mut input = input;
  input.service_type_hash =
    OriginalActionHash(resolve_chain_root(input.service_type_hash.0.clone()));
  let (service_to_entity_link_type, entity_to_service_link_type) = match input.entity.as_str() {
    "request" => (
      LinkTypes::ServiceTypeToRequest,
      LinkTypes::RequestToServiceType,
    ),
    "offer" => (LinkTypes::ServiceTypeToOffer, LinkTypes::OfferToServiceType),
    "user" => (LinkTypes::ServiceTypeToUser, LinkTypes::UserToServiceType),
    _ => {
      return Err(CommonError::InvalidData("Must be request, offer, or user".to_string()).into())
    }
  };

  // Find and delete ServiceType -> Request/Offer links
  let link_type_filter = service_to_entity_link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let service_to_entity_links = get_links(
    LinkQuery::new(input.service_type_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  for link in service_to_entity_links {
    if let Some(target_hash) = link.target.clone().into_action_hash() {
      if target_hash == input.action_hash.0 {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  // Find and delete Request/Offer -> ServiceType links
  let link_type_filter = entity_to_service_link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let entity_to_service_links = get_links(
    LinkQuery::new(input.action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  for link in entity_to_service_links {
    if let Some(target_hash) = link.target.clone().into_action_hash() {
      if target_hash == input.service_type_hash.0 {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  Ok(())
}

/// Update service type links for a request, offer, or user
#[hdk_extern]
pub fn update_service_type_links(input: UpdateServiceTypeLinksInput) -> ExternResult<()> {
  // Canonicalise at receipt: links must anchor at the chain root regardless
  // of which revision hash the caller holds.
  let mut input = input;
  input.new_service_type_hashes = input
    .new_service_type_hashes
    .clone()
    .into_iter()
    .map(resolve_chain_root)
    .collect();
  let entity_to_service_link_type = match input.entity.as_str() {
    "request" => LinkTypes::RequestToServiceType,
    "offer" => LinkTypes::OfferToServiceType,
    "user" => LinkTypes::UserToServiceType,
    _ => {
      return Err(CommonError::InvalidData("Must be request, offer, or user".to_string()).into())
    }
  };

  // Get existing service type links
  let link_type_filter = entity_to_service_link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let existing_links = get_links(
    LinkQuery::new(input.action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  let existing_service_type_hashes: Vec<ActionHash> = existing_links
    .iter()
    .filter_map(|link| link.target.clone().into_action_hash())
    .collect();

  // Remove links that are no longer needed
  for existing_hash in &existing_service_type_hashes {
    if !input.new_service_type_hashes.contains(existing_hash) {
      unlink_from_service_type(ServiceTypeLinkInput {
        service_type_hash: OriginalActionHash(existing_hash.clone()),
        action_hash: input.action_hash.clone(),
        entity: input.entity.clone(),
      })?;
    }
  }

  // Add new links
  for new_hash in &input.new_service_type_hashes {
    if !existing_service_type_hashes.contains(new_hash) {
      link_to_service_type(ServiceTypeLinkInput {
        service_type_hash: OriginalActionHash(new_hash.clone()),
        action_hash: input.action_hash.clone(),
        entity: input.entity.clone(),
      })?;
    }
  }

  Ok(())
}

/// Get all service type hashes linked to a request, offer, or user
#[hdk_extern]
pub fn get_service_types_for_entity(
  input: GetServiceTypeForEntityInput,
) -> ExternResult<Vec<ActionHash>> {
  let entity_to_service_link_type = match input.entity.as_str() {
    "request" => LinkTypes::RequestToServiceType,
    "offer" => LinkTypes::OfferToServiceType,
    "user" => LinkTypes::UserToServiceType,
    _ => {
      return Err(CommonError::InvalidData("Must be request, offer, or user".to_string()).into())
    }
  };

  let link_type_filter = entity_to_service_link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(input.original_action_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  let service_type_hashes: Vec<ActionHash> = links
    .into_iter()
    .filter_map(|link| link.target.into_action_hash())
    .collect();

  Ok(service_type_hashes)
}

/// Delete all service type links for a request or offer (used when deleting the entity)
#[hdk_extern]
pub fn delete_all_service_type_links_for_entity(
  input: GetServiceTypeForEntityInput,
) -> ExternResult<()> {
  let service_type_hashes = get_service_types_for_entity(input.clone())?;

  for service_type_hash in service_type_hashes {
    unlink_from_service_type(ServiceTypeLinkInput {
      service_type_hash: OriginalActionHash(service_type_hash),
      action_hash: input.original_action_hash.clone(),
      entity: input.entity.clone(),
    })?;
  }

  Ok(())
}

/// `latest_service_type_records` against a stand-in host: one batched `get_links` and one
/// batched `get` for a whole list (#635).
#[cfg(test)]
mod batched_read_tests {
  use super::*;
  use hdk::hdk::{set_hdk, MockHdkT};
  use utils::validation_harness::{created_record, set_zome_types};

  fn record(n: u8) -> Record {
    created_record(0, SerializedBytes::from(UnsafeBytes::from(vec![n])))
  }

  fn update_link(target: &Record, micros: i64) -> Link {
    Link {
      author: AgentPubKey::from_raw_36(vec![0; 36]),
      base: ActionHash::from_raw_36(vec![0; 36]).into(),
      target: target.action_address().clone().into(),
      timestamp: Timestamp::from_micros(micros),
      zome_index: 0.into(),
      link_type: 0.into(),
      tag: ().into(),
      create_link_hash: ActionHash::from_raw_36(vec![0; 36]),
    }
  }

  #[test]
  fn reads_the_latest_revisions_in_two_batches_keeping_order_and_leaving_out_missing_ones() {
    let (updated_root, older, newest) = (record(1), record(2), record(3));
    let (missing_root, untouched_root) = (record(4), record(5));
    let roots =
      [&updated_root, &missing_root, &untouched_root].map(|r| r.action_address().clone());
    // Newest first, so taking the last link would pick the wrong revision.
    let updates = vec![
      vec![update_link(&newest, 2), update_link(&older, 1)],
      vec![],
      vec![],
    ];
    let wanted = [&newest, &missing_root, &untouched_root]
      .map(|r| AnyDhtHash::from(r.action_address().clone()));

    let mut host = MockHdkT::new();
    let bases = roots.clone();
    host.expect_get_links().times(1).return_once(move |queries| {
      let asked: Vec<AnyLinkableHash> = queries.into_iter().map(|q| q.base_address).collect();
      assert_eq!(asked, bases.map(AnyLinkableHash::from).to_vec());
      Ok(updates)
    });
    let (a, c) = (newest.clone(), untouched_root.clone());
    host.expect_get().times(1).return_once(move |inputs| {
      let asked: Vec<AnyDhtHash> = inputs.into_iter().map(|i| i.any_dht_hash).collect();
      assert_eq!(asked, wanted.to_vec());
      Ok(vec![Some(a), None, Some(c)])
    });
    set_hdk(host);
    // After `set_hdk`, which takes the HDI too: the link type filter reads the zome's types.
    set_zome_types(8, 32);

    let records = latest_service_type_records(roots.to_vec()).unwrap();
    assert_eq!(records, vec![newest, untouched_root]);
  }
}
