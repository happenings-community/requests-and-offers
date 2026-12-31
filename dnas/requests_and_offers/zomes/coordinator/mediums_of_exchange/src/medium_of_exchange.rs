use hdk::prelude::*;
use mediums_of_exchange_integrity::{EntryTypes, LinkTypes, MediumOfExchange, MediumOfExchangeStatus};
use utils::errors::{AdministrationError, CommonError};
use utils::grants::{can_i, grant_tag, require_grant, Ability};
use utils::links::CatalogueState;
use utils::{
  resolve_chain_root, GetMediumOfExchangeForEntityInput, MediumOfExchangeLinkInput,
  OriginalActionHash, PreviousActionHash, UpdateMediumOfExchangeLinksInput,
};

use crate::external_calls::{
  check_if_agent_is_administrator, check_if_entity_is_accepted, get_agent_user,
};

// Path anchor constants for medium of exchange status
const PENDING_MEDIUMS_OF_EXCHANGE_PATH: &str = "mediums_of_exchange.status.pending";
const APPROVED_MEDIUMS_OF_EXCHANGE_PATH: &str = "mediums_of_exchange.status.approved";
const REJECTED_MEDIUMS_OF_EXCHANGE_PATH: &str = "mediums_of_exchange.status.rejected";

// Helper function to get path entry hash for a status path
fn get_status_path_hash(status_path: &str) -> ExternResult<EntryHash> {
  Path::from(status_path).path_entry_hash()
}

/// A medium of exchange's state: the latest decision linked from it, or pending
/// if there is none. The decision is read from each link's tag, which
/// validation checks against its status entry, so no entry is fetched and none
/// can be missed; ties are broken by the link's hash (#234).
fn current_state(medium_of_exchange_hash: &ActionHash) -> ExternResult<CatalogueState> {
  let filter = LinkTypes::MediumOfExchangeStatusUpdates
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(LinkQuery::new(medium_of_exchange_hash.clone(), filter), GetStrategy::Network)?;
  Ok(utils::links::latest_catalogue_state(&links))
}

/// Records an administrator's decision on a medium of exchange: a status
/// entry carrying their grant, linked from the medium, and, for approved and
/// rejected, an index link on that status path. Nothing is tombstoned: the
/// medium is shared, and the latest decision is what readers see.
fn decide(medium_of_exchange_hash: &ActionHash, state: CatalogueState) -> ExternResult<ActionHash> {
  let grant = require_grant(Ability::Administer, None)?;
  let status_hash = create_entry(EntryTypes::MediumOfExchangeStatus(MediumOfExchangeStatus {
    medium_of_exchange: medium_of_exchange_hash.clone(),
    state: state.clone(),
    grant: Some(grant.clone()),
  }))?;
  create_link(
    medium_of_exchange_hash.clone(),
    status_hash.clone(),
    LinkTypes::MediumOfExchangeStatusUpdates,
    utils::links::catalogue_state_tag(&state),
  )?;
  let path = match state {
    CatalogueState::Approved => Some(APPROVED_MEDIUMS_OF_EXCHANGE_PATH),
    CatalogueState::Rejected => Some(REJECTED_MEDIUMS_OF_EXCHANGE_PATH),
    _ => None,
  };
  if let Some(path) = path {
    create_link(
      get_status_path_hash(path)?,
      medium_of_exchange_hash.clone(),
      LinkTypes::AllMediumsOfExchange,
      grant_tag(&grant),
    )?;
  }
  Ok(status_hash)
}

/// Input for creating/suggesting a new medium of exchange
#[derive(Serialize, Deserialize, Debug)]
pub struct MediumOfExchangeInput {
  pub medium_of_exchange: MediumOfExchange,
}

/// Input for updating a medium of exchange
#[derive(Serialize, Deserialize, Debug)]
pub struct UpdateMediumOfExchangeInput {
  pub original_action_hash: OriginalActionHash,
  pub previous_action_hash: PreviousActionHash,
  pub updated_medium_of_exchange: MediumOfExchange,
}

/// Suggest a new medium of exchange (accepted users only, currency type only, pending approval)
#[hdk_extern]
pub fn suggest_medium_of_exchange(input: MediumOfExchangeInput) -> ExternResult<Record> {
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

  // Validate that non-admin users can only suggest currency types
  if !is_admin && input.medium_of_exchange.exchange_type != "currency" {
    return Err(CommonError::InvalidData(
      "Users can only suggest currency types. Contact an administrator to create base exchange categories.".to_string()
    ).into());
  }

  // Ensure resource_spec_hrea_id is None for suggested entries
  let mut medium_of_exchange = input.medium_of_exchange;
  medium_of_exchange.resource_spec_hrea_id = None;

  // Validation reads the grant, so it is ours, never the caller's: an admin
  // grant if we hold one, else a member grant.
  medium_of_exchange.grant = Some(match can_i(Ability::Administer, None)? {
    Some(grant) => grant,
    None => require_grant(Ability::Participate, None)?,
  });

  // Create the medium of exchange entry
  let medium_of_exchange_hash =
    create_entry(EntryTypes::MediumOfExchange(medium_of_exchange.clone()))?;

  // Get the created record
  let record = get(medium_of_exchange_hash.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the newly created medium of exchange".to_string()),
  )?;

  // Create link from all_mediums_of_exchange path
  let path = Path::from("mediums_of_exchange");
  let path_hash = path.path_entry_hash()?;
  create_link(
    path_hash,
    medium_of_exchange_hash.clone(),
    LinkTypes::AllMediumsOfExchange,
    (),
  )?;

  // Link to pending_mediums_of_exchange path
  let pending_path_hash = get_status_path_hash(PENDING_MEDIUMS_OF_EXCHANGE_PATH)?;
  create_link(
    pending_path_hash,
    medium_of_exchange_hash.clone(),
    LinkTypes::AllMediumsOfExchange,
    (),
  )?;

  Ok(record)
}

/// Create a new medium of exchange (admin only, both base and currency types allowed)
#[hdk_extern]
pub fn create_medium_of_exchange(input: MediumOfExchangeInput) -> ExternResult<Record> {
  // Check admin permission
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  // Ensure resource_spec_hrea_id is None initially (will be set during approval)
  let mut medium_of_exchange = input.medium_of_exchange;
  medium_of_exchange.resource_spec_hrea_id = None;

  // Validation reads the grant, so it is ours, never the caller's.
  medium_of_exchange.grant = Some(require_grant(Ability::Administer, None)?);

  // Create the medium of exchange entry
  let medium_of_exchange_hash =
    create_entry(EntryTypes::MediumOfExchange(medium_of_exchange.clone()))?;

  // Get the created record
  let record = get(medium_of_exchange_hash.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the newly created medium of exchange".to_string()),
  )?;

  // Create link from all_mediums_of_exchange path
  let path = Path::from("mediums_of_exchange");
  let path_hash = path.path_entry_hash()?;
  create_link(
    path_hash,
    medium_of_exchange_hash.clone(),
    LinkTypes::AllMediumsOfExchange,
    (),
  )?;

  // Admin-created entries are approved as they are created.
  decide(&medium_of_exchange_hash, CatalogueState::Approved)?;

  Ok(record)
}

/// Update a medium of exchange (admin only)
#[hdk_extern]
pub fn update_medium_of_exchange(input: UpdateMediumOfExchangeInput) -> ExternResult<Record> {
  // Check admin permission
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  // Get the original record to verify it exists
  get(input.original_action_hash.0.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the original medium of exchange".to_string()),
  )?;

  // Validation reads the grant, so it is ours, never the caller's.
  let mut updated_medium_of_exchange = input.updated_medium_of_exchange;
  updated_medium_of_exchange.grant = Some(require_grant(Ability::Administer, None)?);

  // Update the entry
  let updated_medium_of_exchange_hash = update_entry(
    input.previous_action_hash.into(),
    EntryTypes::MediumOfExchange(updated_medium_of_exchange),
  )?;

  // Create update link. The caller's "original" may itself be a revision, because
  // list surfaces hand back the LATEST record and a record's only identity is its
  // own action hash. Anchoring there would start a rival update chain that
  // get_latest_medium_of_exchange_record never looks at, so the second edit would
  // silently vanish from every list.
  create_link(
    resolve_chain_root(input.original_action_hash.0),
    updated_medium_of_exchange_hash.clone(),
    LinkTypes::MediumOfExchangeUpdates,
    (),
  )?;

  // Get the updated record
  let record = get(updated_medium_of_exchange_hash, GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the updated medium of exchange".to_string()),
  )?;

  Ok(record)
}

/// Retire a medium of exchange (admin only)
#[hdk_extern]
pub fn delete_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<()> {
  // Retires the medium of exchange. It is shared, and listings and exchanges
  // may name it, so it is never tombstoned (#234): an administrator moves its
  // status to retired, and it leaves every list.
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }
  decide(&resolve_chain_root(medium_of_exchange_hash), CatalogueState::Retired)?;
  Ok(())
}

/// Get a medium of exchange by its action hash
#[hdk_extern]
pub fn get_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<Option<Record>> {
  get(medium_of_exchange_hash, GetOptions::default())
}

/// Get the latest version of a medium of exchange given the original action hash
#[hdk_extern]
pub fn get_latest_medium_of_exchange_record(
  original_action_hash: ActionHash,
) -> ExternResult<Option<Record>> {
  // A client may hold a revision: the update links hang off the chain root, and from a
  // revision none are found, so the revision came back as if it were the latest (#229).
  let original_action_hash = resolve_chain_root(original_action_hash);
  let latest_action_hash = latest_medium_of_exchange_action_hash(original_action_hash)?;
  get(latest_action_hash, GetOptions::default())
}

/// The hash of the latest revision of a medium of exchange that counts
/// (`utils::grants::latest_counted_revision`), or the original hash.
fn latest_medium_of_exchange_action_hash(
  original_action_hash: ActionHash,
) -> ExternResult<ActionHash> {
  let link_type_filter = LinkTypes::MediumOfExchangeUpdates
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(original_action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  // The newest revision that counts, not the newest link (`latest_counted_revision`).
  utils::grants::latest_counted_revision(original_action_hash, links)
}

/// Resolve each link target to its latest revision, then fetch them all in one batched
/// `get` (#186). A target whose update links cannot be read is skipped rather than failing
/// the whole list (#233); targets that are not found are dropped, as before #184. A fetch
/// error on any one record still fails the batch, which is also the pre-#184 contract.
fn get_latest_medium_of_exchange_records(links: Vec<Link>) -> ExternResult<Vec<Record>> {
  let get_input: Vec<GetInput> = links
    .into_iter()
    .filter_map(|link| link.target.into_action_hash())
    .filter_map(|original_action_hash| {
      latest_medium_of_exchange_action_hash(original_action_hash.clone())
        .inspect_err(|err| {
          warn!("Skipping medium_of_exchange {original_action_hash} in a list: {err:?}")
        })
        .ok()
    })
    .map(|latest_action_hash| GetInput::new(latest_action_hash.into(), GetOptions::default()))
    .collect();
  let records = HDK
    .with(|hdk| hdk.borrow().get(get_input))?
    .into_iter()
    .flatten()
    .collect();
  Ok(records)
}

/// Get all mediums of exchange
/// Resolve any revision hash to its chain root. Boundary primitive for
/// cross-DHT references: identity questions are answered by this DHT,
/// never decided client-side.
#[hdk_extern]
pub fn resolve_to_original(action_hash: ActionHash) -> ExternResult<ActionHash> {
  Ok(resolve_chain_root(action_hash))
}

#[hdk_extern]
pub fn get_all_mediums_of_exchange(_: ()) -> ExternResult<Vec<Record>> {
  let path = Path::from("mediums_of_exchange");
  let link_type_filter = LinkTypes::AllMediumsOfExchange
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(path.path_entry_hash()?, link_type_filter),
    GetStrategy::Network,
  )?;
  let get_input: Vec<GetInput> = links
    .into_iter()
    .map(|link| {
      GetInput::new(
        link
          .target
          .clone()
          .into_any_dht_hash()
          .expect("Failed to convert link target"),
        GetOptions::default(),
      )
    })
    .collect();
  let records: Vec<Record> = HDK
    .with(|hdk| hdk.borrow().get(get_input))?
    .into_iter()
    .flatten()
    .collect();
  // Retired mediums keep their index link; their status leaves them out.
  let mut current = Vec::new();
  for record in records {
    if current_state(record.action_address())? != CatalogueState::Retired {
      current.push(record);
    }
  }
  Ok(current)
}

/// Get pending mediums of exchange (admin only)
#[hdk_extern]
pub fn get_pending_mediums_of_exchange(_: ()) -> ExternResult<Vec<Record>> {
  // Check admin permission
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  get_mediums_of_exchange_by_status(PENDING_MEDIUMS_OF_EXCHANGE_PATH)
}

/// Get approved mediums of exchange
#[hdk_extern]
pub fn get_approved_mediums_of_exchange(_: ()) -> ExternResult<Vec<Record>> {
  get_mediums_of_exchange_by_status(APPROVED_MEDIUMS_OF_EXCHANGE_PATH)
}

/// Get rejected mediums of exchange (admin only)
#[hdk_extern]
pub fn get_rejected_mediums_of_exchange(_: ()) -> ExternResult<Vec<Record>> {
  // Check admin permission
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  get_mediums_of_exchange_by_status(REJECTED_MEDIUMS_OF_EXCHANGE_PATH)
}

// Helper function to get mediums of exchange by status
fn get_mediums_of_exchange_by_status(status_path: &str) -> ExternResult<Vec<Record>> {
  // The status path indexes every medium that ever reached that status; its
  // latest status entry says whether it is there now.
  let wanted = match status_path {
    APPROVED_MEDIUMS_OF_EXCHANGE_PATH => CatalogueState::Approved,
    REJECTED_MEDIUMS_OF_EXCHANGE_PATH => CatalogueState::Rejected,
    _ => CatalogueState::Pending,
  };
  let path_hash = get_status_path_hash(status_path)?;
  let link_type_filter = LinkTypes::AllMediumsOfExchange
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(path_hash, link_type_filter),
    GetStrategy::Network,
  )?;
  // One record per medium, and only those whose current decision is the one
  // asked for: a decision is a status entry, and nothing is tombstoned (#234).
  let mut seen = std::collections::HashSet::new();
  let mut kept = Vec::new();
  for link in links {
    if let Some(target_hash) = link.target.clone().into_action_hash() {
      if seen.insert(target_hash.clone()) && current_state(&target_hash)? == wanted {
        kept.push(link);
      }
    }
  }
  get_latest_medium_of_exchange_records(kept)
}

/// Approve a medium of exchange (admin only)
/// This creates hREA ResourceSpecification and updates the entry
#[hdk_extern]
pub fn approve_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<()> {
  // Check admin permission
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  // Status paths and the update chain are both keyed by the chain root; the admin
  // table hands us whatever hash its row carries, which is a revision after an edit.
  let medium_of_exchange_hash = resolve_chain_root(medium_of_exchange_hash);

  // Approving rewrites the entry to stamp the hREA resource-spec id on it, so read
  // the LATEST revision: reading the root would silently roll back every edit made
  // since creation.
  let record = get_latest_medium_of_exchange_record(medium_of_exchange_hash.clone())?.ok_or(
    CommonError::EntryNotFound("Could not find the medium of exchange".to_string()),
  )?;
  let latest_action_hash = record.action_address().clone();

  // Extract the entry
  let entry = match record.entry().to_app_option::<MediumOfExchange>() {
    Ok(Some(medium_of_exchange)) => medium_of_exchange,
    Ok(None) => {
      return Err(CommonError::EntryNotFound("MediumOfExchange entry not found".to_string()).into())
    }
    Err(e) => return Err(CommonError::Serialize(e).into()),
  };

  // TODO: Create hREA ResourceSpecification here
  // For now, we'll use a placeholder ID - this will be implemented when hREA integration is added
  let resource_spec_id = format!("hrea_resource_spec_{}", entry.code);

  // Update the entry with the hREA ResourceSpecification ID. An update needs an
  // admin grant, so this approval carries ours rather than the revision's.
  let updated_entry = MediumOfExchange {
    code: entry.code,
    name: entry.name,
    description: entry.description,
    exchange_type: entry.exchange_type,
    resource_spec_hrea_id: Some(resource_spec_id),
    grant: Some(require_grant(Ability::Administer, None)?),
  };

  // Create update entry on top of the latest revision, keeping one linear chain.
  let updated_hash = update_entry(
    latest_action_hash,
    EntryTypes::MediumOfExchange(updated_entry),
  )?;

  // Create update link, anchored at the chain root like every other revision link.
  create_link(
    medium_of_exchange_hash.clone(),
    updated_hash,
    LinkTypes::MediumOfExchangeUpdates,
    (),
  )?;

  decide(&medium_of_exchange_hash, CatalogueState::Approved)?;

  Ok(())
}

/// Reject a medium of exchange (admin only)
#[hdk_extern]
pub fn reject_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<()> {
  // Check admin permission
  let is_admin = check_if_agent_is_administrator(agent_info()?.agent_initial_pubkey)?;
  if !is_admin {
    return Err(AdministrationError::Unauthorized.into());
  }

  // Status paths are keyed by the chain root (see approve_medium_of_exchange).
  let medium_of_exchange_hash = resolve_chain_root(medium_of_exchange_hash);

  decide(&medium_of_exchange_hash, CatalogueState::Rejected)?;

  Ok(())
}

/// Get requests linked to a medium of exchange
#[hdk_extern]
pub fn get_requests_for_medium_of_exchange(
  medium_of_exchange_hash: ActionHash,
) -> ExternResult<Vec<Record>> {
  let link_type_filter = LinkTypes::MediumOfExchangeToRequest
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(
    LinkQuery::new(medium_of_exchange_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  // A removed listing leaves every public list (ruling 51).
  without_removed(get_records_for_medium_of_exchange(links)?, "requests")
}

/// Get offers linked to a medium of exchange
#[hdk_extern]
pub fn get_offers_for_medium_of_exchange(
  medium_of_exchange_hash: ActionHash,
) -> ExternResult<Vec<Record>> {
  let link_type_filter = LinkTypes::MediumOfExchangeToOffer
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(
    LinkQuery::new(medium_of_exchange_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  // A removed listing leaves every public list (ruling 51).
  without_removed(get_records_for_medium_of_exchange(links)?, "offers")
}

// Helper function to get records for a medium of exchange
/// The records the links point at. A target that reads nothing is skipped, as the offer
/// and request lists do (#233): a deleted listing's links and its records are removed by
/// different authorities, so for a while a link can outlive its record, and that one
/// listing must not fail the whole list.
fn get_records_for_medium_of_exchange(links: Vec<Link>) -> ExternResult<Vec<Record>> {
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

/// Get medium of exchange for an entity (request or offer)
#[hdk_extern]
pub fn get_medium_of_exchange_for_entity(
  input: GetMediumOfExchangeForEntityInput,
) -> ExternResult<Option<ActionHash>> {
  let link_type = match input.entity.as_str() {
    "request" => LinkTypes::RequestToMediumOfExchange,
    "offer" => LinkTypes::OfferToMediumOfExchange,
    _ => return Err(CommonError::InvalidData("Must be request or offer".to_string()).into()),
  };

  let link_type_filter = link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(input.original_action_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  let medium_of_exchange_hash = links
    .first()
    .map(|link| link.target.clone().into_action_hash().unwrap());

  Ok(medium_of_exchange_hash)
}

/// Create a bidirectional link between a medium of exchange and a request or offer
#[hdk_extern]
pub fn link_to_medium_of_exchange(input: MediumOfExchangeLinkInput) -> ExternResult<()> {
  link_medium_of_exchange(input, true)
}

/// Writes the two links between a medium of exchange and a request or offer. With
/// `check_approval`, only an approved medium is linked; an edit relinking a medium its
/// listing already names skips that, so a listing naming a retired medium can still be
/// edited (#687 review, point 2).
fn link_medium_of_exchange(input: MediumOfExchangeLinkInput, check_approval: bool) -> ExternResult<()> {
  // Canonicalise at receipt: links must anchor at the chain root regardless
  // of which revision hash the caller holds.
  let mut input = input;
  input.medium_of_exchange_hash =
    OriginalActionHash(resolve_chain_root(input.medium_of_exchange_hash.0.clone()));
  let (medium_to_entity_link_type, entity_to_medium_link_type) = match input.entity.as_str() {
    "request" => (
      LinkTypes::MediumOfExchangeToRequest,
      LinkTypes::RequestToMediumOfExchange,
    ),
    "offer" => (
      LinkTypes::MediumOfExchangeToOffer,
      LinkTypes::OfferToMediumOfExchange,
    ),
    _ => return Err(CommonError::InvalidData("Must be request or offer".to_string()).into()),
  };

  // Check if the medium of exchange is approved
  let is_approved = !check_approval || is_medium_of_exchange_approved(input.medium_of_exchange_hash.0.clone())?;
  if !is_approved {
    return Err(
      CommonError::InvalidData(
        "Cannot link to a medium of exchange that is not approved".to_string(),
      )
      .into(),
    );
  }

  // Create MediumOfExchange -> Request/Offer link
  create_link(
    input.medium_of_exchange_hash.clone(),
    input.action_hash.clone(),
    medium_to_entity_link_type,
    (),
  )?;

  // Create Request/Offer -> MediumOfExchange link
  create_link(
    input.action_hash,
    input.medium_of_exchange_hash,
    entity_to_medium_link_type,
    (),
  )?;

  Ok(())
}

/// Remove bidirectional links between a medium of exchange and a request or offer
#[hdk_extern]
pub fn unlink_from_medium_of_exchange(input: MediumOfExchangeLinkInput) -> ExternResult<()> {
  // Canonicalise at receipt: links must anchor at the chain root regardless
  // of which revision hash the caller holds.
  let mut input = input;
  input.medium_of_exchange_hash =
    OriginalActionHash(resolve_chain_root(input.medium_of_exchange_hash.0.clone()));
  let (medium_to_entity_link_type, entity_to_medium_link_type) = match input.entity.as_str() {
    "request" => (
      LinkTypes::MediumOfExchangeToRequest,
      LinkTypes::RequestToMediumOfExchange,
    ),
    "offer" => (
      LinkTypes::MediumOfExchangeToOffer,
      LinkTypes::OfferToMediumOfExchange,
    ),
    _ => return Err(CommonError::InvalidData("Must be request or offer".to_string()).into()),
  };

  // Find and delete MediumOfExchange -> Request/Offer links
  let link_type_filter = medium_to_entity_link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let medium_to_entity_links = get_links(
    LinkQuery::new(input.medium_of_exchange_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  for link in medium_to_entity_links {
    if let Some(target_hash) = link.target.clone().into_action_hash() {
      if target_hash == input.action_hash.0 {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  // Find and delete Request/Offer -> MediumOfExchange links
  let link_type_filter = entity_to_medium_link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let entity_to_medium_links = get_links(
    LinkQuery::new(input.action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  for link in entity_to_medium_links {
    if let Some(target_hash) = link.target.clone().into_action_hash() {
      if target_hash == input.medium_of_exchange_hash.0 {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  Ok(())
}

/// Update medium of exchange links for a request or offer
#[hdk_extern]
pub fn update_medium_of_exchange_links(
  input: UpdateMediumOfExchangeLinksInput,
) -> ExternResult<()> {
  // Canonicalise at receipt: links must anchor at the chain root regardless
  // of which revision hash the caller holds.
  let mut input = input;
  input.new_medium_of_exchange_hashes = input
    .new_medium_of_exchange_hashes
    .clone()
    .into_iter()
    .map(resolve_chain_root)
    .collect();
  let entity_to_medium_link_type = match input.entity.as_str() {
    "request" => LinkTypes::RequestToMediumOfExchange,
    "offer" => LinkTypes::OfferToMediumOfExchange,
    _ => return Err(CommonError::InvalidData("Must be request or offer".to_string()).into()),
  };

  // Get existing medium of exchange links
  let link_type_filter = entity_to_medium_link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let existing_links = get_links(
    LinkQuery::new(input.action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  let existing_medium_of_exchange_hashes: Vec<ActionHash> = existing_links
    .iter()
    .filter_map(|link| link.target.clone().into_action_hash())
    .collect();

  // Remove links that are no longer needed
  for existing_hash in &existing_medium_of_exchange_hashes {
    if !input.new_medium_of_exchange_hashes.contains(existing_hash) {
      unlink_from_medium_of_exchange(MediumOfExchangeLinkInput {
        medium_of_exchange_hash: OriginalActionHash(existing_hash.clone()),
        action_hash: input.action_hash.clone(),
        entity: input.entity.clone(),
      })?;
    }
  }

  // What the listing's original already names is kept whatever its state now: a
  // retired medium stays on a listing being edited. Only a new one must be approved.
  let named_by_original: Vec<ActionHash> = get_links(
    LinkQuery::new(
      resolve_chain_root(input.action_hash.0.clone()),
      entity_to_medium_link_type
        .try_into_filter()
        .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?,
    ),
    GetStrategy::Network,
  )?
  .into_iter()
  .filter_map(|link| link.target.into_action_hash())
  .collect();

  // Add new links
  for new_hash in &input.new_medium_of_exchange_hashes {
    if !existing_medium_of_exchange_hashes.contains(new_hash) {
      link_medium_of_exchange(
        MediumOfExchangeLinkInput {
          medium_of_exchange_hash: OriginalActionHash(new_hash.clone()),
          action_hash: input.action_hash.clone(),
          entity: input.entity.clone(),
        },
        !named_by_original.contains(new_hash),
      )?;
    }
  }

  Ok(())
}

/// Get all medium of exchange hashes linked to a request or offer
#[hdk_extern]
pub fn get_mediums_of_exchange_for_entity(
  input: GetMediumOfExchangeForEntityInput,
) -> ExternResult<Vec<ActionHash>> {
  let entity_to_medium_link_type = match input.entity.as_str() {
    "request" => LinkTypes::RequestToMediumOfExchange,
    "offer" => LinkTypes::OfferToMediumOfExchange,
    _ => return Err(CommonError::InvalidData("Must be request or offer".to_string()).into()),
  };

  let link_type_filter = entity_to_medium_link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(input.original_action_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  let medium_of_exchange_hashes: Vec<ActionHash> = links
    .into_iter()
    .filter_map(|link| link.target.into_action_hash())
    .collect();

  Ok(medium_of_exchange_hashes)
}

/// The state of a medium of exchange: pending, approved, rejected or retired. The listing
/// page reads it to tell a listing's author that a medium they name was retired.
#[hdk_extern]
pub fn get_medium_of_exchange_status(medium_of_exchange_hash: ActionHash) -> ExternResult<String> {
  Ok(current_state(&resolve_chain_root(medium_of_exchange_hash))?.as_str().to_string())
}

/// Delete all medium of exchange links for a request or offer (used when deleting the entity)
#[hdk_extern]
pub fn delete_all_medium_of_exchange_links_for_entity(
  input: GetMediumOfExchangeForEntityInput,
) -> ExternResult<()> {
  let original_action_hash = input.original_action_hash.clone();
  let entity = input.entity.clone();
  let medium_of_exchange_hashes = get_mediums_of_exchange_for_entity(input)?;

  for medium_of_exchange_hash in medium_of_exchange_hashes {
    unlink_from_medium_of_exchange(MediumOfExchangeLinkInput {
      medium_of_exchange_hash: OriginalActionHash(medium_of_exchange_hash),
      action_hash: original_action_hash.clone(),
      entity: entity.clone(),
    })?;
  }

  Ok(())
}

/// Check if a medium of exchange is approved (for internal use)
#[hdk_extern]
pub fn is_medium_of_exchange_approved(medium_of_exchange_hash: ActionHash) -> ExternResult<bool> {
  Ok(current_state(&resolve_chain_root(medium_of_exchange_hash))? == CatalogueState::Approved)
}

/// The decision that approved a medium of exchange: the status entry behind its
/// current state, when that state is approved. A listing names it, and
/// validation checks it (#257).
#[hdk_extern]
pub fn get_medium_of_exchange_approval(medium_of_exchange_hash: ActionHash) -> ExternResult<Option<ActionHash>> {
  let filter = LinkTypes::MediumOfExchangeStatusUpdates
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(resolve_chain_root(medium_of_exchange_hash), filter),
    GetStrategy::Network,
  )?;
  Ok(match utils::links::latest_catalogue_decision(&links) {
    Some((CatalogueState::Approved, status)) => Some(status),
    _ => None,
  })
}

/// Leaves out each listing whose latest revision is removed (ruling 51).
fn without_removed(records: Vec<Record>, zome: &str) -> ExternResult<Vec<Record>> {
  let mut kept = Vec::new();
  for record in records {
    let root = utils::resolve_chain_root(record.action_address().clone());
    // One listing that cannot be read is left out, as the listing readers do,
    // rather than failing the whole list.
    match utils::listing_authority::listing_is_removed(zome, root.clone()) {
      Ok(false) => kept.push(record),
      Ok(true) => {}
      Err(e) => warn!("leaving out a listing in {zome} whose state could not be read ({root}): {e:?}"),
    }
  }
  // And one of an organisation that is not accepted, as every public list does.
  Ok(utils::listing_authority::keep_public(kept))
}

/// Each retired medium of exchange, when it was retired, and the active listings that still name
/// it (#687 review, point 2): what administrators and stewards review after a retirement.
/// Their authors are told on the listing; after `RETIREMENT_GRACE_DAYS` the listing may be
/// removed. Every medium of exchange ever approved keeps its index link, so the retired ones are
/// found among them. A listing whose state cannot be read is left out, as the lists do.
#[hdk_extern]
pub fn get_listings_naming_retired_mediums_of_exchange(_: ()) -> ExternResult<Vec<utils::listings::RetiredItemListings>> {
  let filter = |link_type: LinkTypes| {
    link_type
      .try_into_filter()
      .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))
  };
  let mut seen: Vec<ActionHash> = Vec::new();
  let mut retired = Vec::new();
  let approved = get_links(
    LinkQuery::new(get_status_path_hash(APPROVED_MEDIUMS_OF_EXCHANGE_PATH)?, filter(LinkTypes::AllMediumsOfExchange)?),
    GetStrategy::Network,
  )?;
  for link in approved {
    let Some(item) = link.target.into_action_hash() else { continue };
    if seen.contains(&item) {
      continue;
    }
    seen.push(item.clone());
    let decisions = get_links(LinkQuery::new(item.clone(), filter(LinkTypes::MediumOfExchangeStatusUpdates)?), GetStrategy::Network)?;
    let Some((CatalogueState::Retired, retired_at)) = utils::links::latest_catalogue_decision_at(&decisions) else {
      continue;
    };
    let mut listings = |link_type: LinkTypes, zome: &str| -> ExternResult<Vec<ActionHash>> {
      let mut roots: Vec<ActionHash> = Vec::new();
      for link in get_links(LinkQuery::new(item.clone(), filter(link_type)?), GetStrategy::Network)? {
        let Some(hash) = link.target.into_action_hash() else { continue };
        let root = resolve_chain_root(hash);
        if roots.contains(&root) {
          continue;
        }
        match utils::listing_authority::listing_is_active(zome, root.clone()) {
          Ok(true) => roots.push(root),
          Ok(false) => {}
          Err(e) => warn!("leaving out a listing in {zome} whose state could not be read ({root}): {e:?}"),
        }
      }
      Ok(roots)
    };
    let offers = listings(LinkTypes::MediumOfExchangeToOffer, "offers")?;
    let requests = listings(LinkTypes::MediumOfExchangeToRequest, "requests")?;
    if !offers.is_empty() || !requests.is_empty() {
      retired.push(utils::listings::RetiredItemListings { item, retired_at, offers, requests });
    }
  }
  Ok(retired)
}
