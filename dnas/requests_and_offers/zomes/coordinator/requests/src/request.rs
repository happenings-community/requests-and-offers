use hdk::prelude::*;
use requests_integrity::*;
use utils::{
  chain_hashes, delete_chain,
  errors::{AdministrationError, CommonError, UsersError},
  find_original_action_hash, get_update_links,
  grants::{require_grant, Ability},
  resolve_chain_root, EntityActionHash, GetMediumOfExchangeForEntityInput,
  GetServiceTypeForEntityInput, MediumOfExchangeLinkInput, OriginalActionHash, PreviousActionHash,
  ServiceTypeLinkInput, UpdateMediumOfExchangeLinksInput, UpdateServiceTypeLinksInput,
};

use crate::external_calls::{
  check_if_agent_is_administrator, check_if_entity_is_accepted,
  delete_all_medium_of_exchange_links_for_entity, delete_all_service_type_links_for_entity,
  get_agent_user, get_medium_of_exchange_approval, get_service_type_approval, link_to_medium_of_exchange, link_to_service_type,
  update_medium_of_exchange_links, update_service_type_links,
};

#[derive(Debug, Serialize, Deserialize)]
pub struct RequestInput {
  request: Request,
  organization: Option<ActionHash>,
  /// A listing names one service. The plural lives on the agreement, as
  /// several Commitments, not on the listing.
  service_type_hash: ActionHash,
  medium_of_exchange_hashes: Vec<ActionHash>,
}

/// Each medium a new listing names, resolved to its original record, with the
/// decision that approved it, in the order given. Refuses a medium named
/// twice, more than eight, or one that is not approved now.
fn approved_mediums(hashes: &[ActionHash]) -> ExternResult<(Vec<ActionHash>, Vec<ActionHash>)> {
  let mut mediums = Vec::new();
  let mut approvals = Vec::new();
  for hash in hashes {
    let medium = resolve_chain_root(hash.clone());
    if mediums.contains(&medium) {
      return Err(CommonError::InvalidData("That medium of exchange is named twice".to_string()).into());
    }
    approvals.push(get_medium_of_exchange_approval(medium.clone())?.ok_or(CommonError::InvalidData(
      "That medium of exchange is not approved".to_string(),
    ))?);
    mediums.push(medium);
  }
  if mediums.len() > utils::listings::MAX_MEDIUMS_OF_EXCHANGE {
    return Err(
      CommonError::InvalidData(format!(
        "A listing names at most {} mediums of exchange",
        utils::listings::MAX_MEDIUMS_OF_EXCHANGE
      ))
      .into(),
    );
  }
  Ok((mediums, approvals))
}

/// Whether an update names the same mediums as the listing, in any order: the
/// form may list them in another order than the entry holds them.
fn same_mediums(given: &[ActionHash], held: &[ActionHash]) -> bool {
  let mut given: Vec<ActionHash> = given.iter().cloned().map(resolve_chain_root).collect();
  let mut held = held.to_vec();
  given.sort();
  given.dedup();
  held.sort();
  given == held
}

#[hdk_extern]
pub fn create_request(input: RequestInput) -> ExternResult<Record> {
  let user_links = get_agent_user(agent_info()?.agent_initial_pubkey)?;
  if user_links.is_empty() {
    return Err(UsersError::UserProfileRequired.into());
  }

  // Ensure the user's profile is accepted
  let user_hash = user_links[0]
    .target
    .clone()
    .into_action_hash()
    .ok_or(CommonError::ActionHashNotFound("user".to_string()))?;
  let is_accepted = check_if_entity_is_accepted(EntityActionHash {
    entity_original_action_hash: OriginalActionHash(user_hash),
    entity: "users".to_string(),
  })?;
  if !is_accepted {
    return Err(AdministrationError::EntityNotAccepted("users".to_string()).into());
  }

  // The validator checks a member grant; the profile checks above give the
  // clearer error first.
  let grant = require_grant(Ability::Participate, None)?;
  let mut request = input.request;
  request.grant = Some(grant);
  // The listing's one service type goes on the entry, where validation holds
  // it fixed (#257); the link below is an index of it. Validation accepts only
  // the type's original record, and a client may hold a revision (the list of
  // approved types returns the latest), so resolve it as every link site does.
  let service_type_hash = resolve_chain_root(input.service_type_hash.clone());
  // Validation also requires the decision that approved it (#257). Only the
  // type's current decision is named, so a retired or rejected type is refused
  // here, before writing.
  request.service_type_approval = Some(
    get_service_type_approval(service_type_hash.clone())?.ok_or(CommonError::InvalidData(
      "That service type is not approved".to_string(),
    ))?,
  );
  request.service_type_hash = Some(service_type_hash);
  // The mediums of exchange, part of the terms, go on the entry too, each with
  // the decision that approved it; validation holds both lists fixed.
  let (medium_hashes, medium_approvals) = approved_mediums(&input.medium_of_exchange_hashes)?;
  request.medium_of_exchange_hashes = medium_hashes.clone();
  request.medium_of_exchange_approvals = medium_approvals;
  let request_hash = create_entry(&EntryTypes::Request(request))?;

  let record = get(request_hash.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the newly created request".to_string()),
  )?;

  // Create link from requests.active path
  let path = Path::from("requests.active");
  let path_hash = path.path_entry_hash()?;
  create_link(
    path_hash.clone(),
    request_hash.clone(),
    LinkTypes::ActiveRequests,
    (),
  )?;

  // Get user profile links to link the request
  let user_profile_links = get_agent_user(agent_info()?.agent_initial_pubkey)?;

  // Link to the creator's user profile
  if !user_profile_links.is_empty() {
    create_link(
      user_profile_links[0].target.clone(),
      request_hash.clone(),
      LinkTypes::UserRequests,
      (),
    )?;
    create_link(
      request_hash.clone(),
      user_profile_links[0].target.clone(),
      LinkTypes::RequestCreator,
      (),
    )?;
  }

  if input.organization.is_some() {
    create_link(
      input.organization.clone().unwrap(),
      request_hash.clone(),
      LinkTypes::OrganizationRequests,
      (),
    )?;
    create_link(
      request_hash.clone(),
      input.organization.clone().unwrap(),
      LinkTypes::RequestOrganization,
      (),
    )?;
  }

  // Create the bidirectional link to this listing's service type
  link_to_service_type(ServiceTypeLinkInput {
    service_type_hash: OriginalActionHash(input.service_type_hash),
    action_hash: OriginalActionHash(request_hash.clone()),
    entity: "request".to_string(),
  })?;

  // Create bidirectional links to mediums of exchange
  for medium_of_exchange_hash in medium_hashes {
    link_to_medium_of_exchange(MediumOfExchangeLinkInput {
      medium_of_exchange_hash: OriginalActionHash(medium_of_exchange_hash),
      action_hash: OriginalActionHash(request_hash.clone()),
      entity: "request".to_string(),
    })?;
  }

  Ok(record)
}

#[hdk_extern]
pub fn get_request(action_hash: ActionHash) -> ExternResult<Option<Record>> {
  get(action_hash, GetOptions::default())
}

#[hdk_extern]
pub fn get_latest_request_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>> {
  // A client may hold a revision: the update links hang off the chain root, and from a
  // revision none are found, so the revision came back as if it were the latest (#229).
  let original_action_hash = resolve_chain_root(original_action_hash);
  // A request its creator has tombstoned is gone, whatever revision a link
  // points at. Its update chain's links stay (#234), so read the tombstone on
  // the original record rather than relying on those links having gone.
  if let Some(Details::Record(details)) =
    get_details(original_action_hash.clone(), GetOptions::default())?
  {
    if !details.deletes.is_empty() {
      return Ok(None);
    }
  }
  let latest_action_hash = latest_request_action_hash(original_action_hash)?;
  get(latest_action_hash, GetOptions::default())
}

/// The hash of the latest revision of a request: the newest `RequestUpdates` target, or the
/// original hash when it was never updated.
fn latest_request_action_hash(original_action_hash: ActionHash) -> ExternResult<ActionHash> {
  let link_type_filter = LinkTypes::RequestUpdates
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(original_action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  let latest_link = links
    .into_iter()
    .max_by(|link_a, link_b| link_a.timestamp.cmp(&link_b.timestamp));
  Ok(match latest_link {
    Some(link) => link
      .target
      .clone()
      .into_action_hash()
      .ok_or(CommonError::ActionHashNotFound("request".to_string()))?,
    None => original_action_hash,
  })
}

/// Resolve each link target to its latest revision, then fetch them all in one batched
/// `get` (#186). A target whose update links cannot be read is skipped rather than failing
/// the whole list (#233); targets that are not found are dropped, as before #184. A fetch
/// error on any one record still fails the batch, which is also the pre-#184 contract.
fn get_latest_request_records(links: Vec<Link>) -> ExternResult<Vec<Record>> {
  let get_input: Vec<GetInput> = links
    .into_iter()
    .filter_map(|link| link.target.into_action_hash())
    .filter_map(|original_action_hash| {
      latest_request_action_hash(original_action_hash.clone())
        .inspect_err(|err| warn!("Skipping request {original_action_hash} in a list: {err:?}"))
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

#[hdk_extern]
pub fn get_latest_request(original_action_hash: ActionHash) -> ExternResult<Request> {
  let record = get_latest_request_record(original_action_hash.clone())?.ok_or(
    CommonError::EntryNotFound(format!(
      "Request not found for action hash: {}",
      original_action_hash
    )),
  )?;

  record
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?
    .ok_or(CommonError::EntryNotFound("Could not deserialize request entry".to_string()).into())
}

#[hdk_extern]
pub fn get_active_requests(_: ()) -> ExternResult<Vec<Record>> {
  let path = Path::from("requests.active");
  let path_hash = path.path_entry_hash()?;
  let link_type_filter = LinkTypes::ActiveRequests
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(path_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  // Resolve the LATEST record per link target so edits are visible on list
  // surfaces (Bug 4 fix).
  // Archived requests keep their link; their status leaves them out (#234).
  Ok(
    get_latest_request_records(links)?
      .into_iter()
      .filter(|record| {
        let request: Option<Request> = record.entry().to_app_option().ok().flatten();
        request.map(|l| l.status == ListingStatus::Active).unwrap_or(false)
      })
      .collect(),
  )
}

#[hdk_extern]
pub fn get_archived_requests(_: ()) -> ExternResult<Vec<Record>> {
  let path = Path::from("requests.archived");
  let path_hash = path.path_entry_hash()?;
  let link_type_filter = LinkTypes::ArchivedRequests
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(path_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  get_latest_request_records(links)
}

#[hdk_extern]
pub fn get_user_requests(user_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let link_type_filter = LinkTypes::UserRequests
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  // NOTE: Using GetStrategy::Local here since this is called by get_my_listings
  // which should only return the user's own requests from their local source chain
  let links = get_links(
    LinkQuery::new(user_hash.clone(), link_type_filter),
    GetStrategy::Local,
  )?;
  get_latest_request_records(links)
}

#[hdk_extern]
pub fn get_organization_requests(organization_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let link_type_filter = LinkTypes::OrganizationRequests
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(organization_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  let get_input: Vec<GetInput> = links
    .into_iter()
    .map(|link| {
      link
        .target
        .into_any_dht_hash()
        .ok_or(CommonError::ActionHashNotFound("request".to_string()))
        .map(|hash| GetInput::new(hash, GetOptions::default()))
    })
    .collect::<Result<Vec<GetInput>, CommonError>>()?;

  let records = HDK.with(|hdk| hdk.borrow().get(get_input))?;
  let records: Vec<Record> = records.into_iter().flatten().collect();
  Ok(records)
}

#[hdk_extern]
pub fn get_request_creator(request_hash: ActionHash) -> ExternResult<Option<ActionHash>> {
  let link_type_filter = LinkTypes::RequestCreator
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(request_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  if links.is_empty() {
    Ok(None)
  } else {
    Ok(Some(links[0].target.clone().into_action_hash().ok_or(
      CommonError::ActionHashNotFound("request creator".to_string()),
    )?))
  }
}

#[hdk_extern]
pub fn get_request_organization(request_hash: ActionHash) -> ExternResult<Option<ActionHash>> {
  let link_type_filter = LinkTypes::RequestOrganization
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(request_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  if links.is_empty() {
    Ok(None)
  } else {
    Ok(Some(links[0].target.clone().into_action_hash().ok_or(
      CommonError::ActionHashNotFound("request organization".to_string()),
    )?))
  }
}

#[hdk_extern]
pub fn get_user_active_requests(user_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let all_requests = get_user_requests(user_hash)?;
  let filtered = all_requests
    .into_iter()
    .filter(|record| {
      // get_user_requests returns each request's latest revision already. Reading it again
      // walked each chain back to its root, once per request.
      let request: Result<Request, _> = record.clone().try_into();
      matches!(request, Ok(request) if request.status == ListingStatus::Active)
    })
    .collect();
  Ok(filtered)
}

#[hdk_extern]
pub fn get_user_archived_requests(user_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let all_requests = get_user_requests(user_hash)?;
  let filtered = all_requests
    .into_iter()
    .filter(|record| {
      // get_user_requests returns each request's latest revision already. Reading it again
      // walked each chain back to its root, once per request.
      let request: Result<Request, _> = record.clone().try_into();
      matches!(request, Ok(request) if request.status == ListingStatus::Archived)
    })
    .collect();
  Ok(filtered)
}

#[derive(Serialize, Deserialize, Debug)]
pub struct UpdateRequestInput {
  pub original_action_hash: OriginalActionHash,
  pub previous_action_hash: PreviousActionHash,
  pub updated_request: Request,
  pub service_type_hash: ActionHash,
  pub medium_of_exchange_hashes: Vec<ActionHash>,
}

#[hdk_extern]
pub fn update_request(input: UpdateRequestInput) -> ExternResult<Record> {
  let original_record = get(input.original_action_hash.0.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the original request".to_string()),
  )?;
  let agent_pubkey = agent_info()?.agent_initial_pubkey;

  // Check if the agent is the author or an administrator. The author is the
  // request's creator, as the validator reads it: the client's "original" may be
  // a revision an admin wrote, so read the chain's root.
  let creator_record = get(
    resolve_chain_root(input.original_action_hash.0.clone()),
    GetOptions::default(),
  )?
  .ok_or(CommonError::EntryNotFound(
    "Could not find the original request".to_string(),
  ))?;
  let author = creator_record.action().author().clone();
  let is_author = author == agent_pubkey;
  let is_admin = check_if_agent_is_administrator(agent_pubkey.clone())?;

  if !is_author && !is_admin {
    return Err(UsersError::NotAuthor.into());
  }

  // Check if request is archived (archived requests cannot be edited)
  let current_request: Request = original_record
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?
    .ok_or(CommonError::EntryNotFound(
      "Could not deserialize request entry".to_string(),
    ))?;

  // A listing's service type is its identity: an update keeps it, and
  // validation refuses one that does not (#257). Say so here, before writing.
  let service_type_hash =
    current_request
      .service_type_hash
      .clone()
      .ok_or(CommonError::InvalidData(
        "This request names no service type".to_string(),
      ))?;
  if resolve_chain_root(input.service_type_hash.clone()) != service_type_hash {
    return Err(
      CommonError::InvalidData(
        "A request's service type cannot change; publish a new listing for a different one"
          .to_string(),
      )
      .into(),
    );
  }

  if current_request.status == ListingStatus::Archived {
    return Err(CommonError::CannotUpdateArchived("request".to_string()).into());
  }

  // The creator needs no grant; an admin carries theirs. Never the client's.
  let mut updated_request = input.updated_request;
  updated_request.service_type_hash = Some(service_type_hash.clone());
  updated_request.service_type_approval = current_request.service_type_approval.clone();
  // The mediums are part of the terms: an update keeps them, and validation
  // refuses one that does not. Say so here, before writing.
  if !same_mediums(&input.medium_of_exchange_hashes, &current_request.medium_of_exchange_hashes) {
    return Err(
      CommonError::InvalidData(
        "A request's mediums of exchange cannot change; publish a new listing for different ones"
          .to_string(),
      )
      .into(),
    );
  }
  updated_request.medium_of_exchange_hashes = current_request.medium_of_exchange_hashes.clone();
  updated_request.medium_of_exchange_approvals = current_request.medium_of_exchange_approvals.clone();
  updated_request.grant = if is_author {
    None
  } else {
    Some(require_grant(Ability::Administer, None)?)
  };
  let updated_request_hash = update_entry(input.previous_action_hash.into(), &updated_request)?;

  // The active list links each request's original record once, at creation, and
  // is never rewritten: readers take the latest revision and its status. So an
  // edit by an administrator never tombstones a link the creator wrote (#234).

  // Create the update tracking link (root -> updated, for get_latest_request_record).
  // Anchored at the chain root, not at the caller\'s "original", which may
  // itself be a revision, so every surface finds every edit.
  create_link(
    resolve_chain_root(input.original_action_hash.0),
    updated_request_hash.clone(),
    LinkTypes::RequestUpdates,
    (),
  )?;

  // Update service type links using the service_types zome
  update_service_type_links(UpdateServiceTypeLinksInput {
    action_hash: OriginalActionHash(updated_request_hash.clone()),
    entity: "request".to_string(),
    // The shared link machinery stays plural: users carry several skills.
    new_service_type_hashes: vec![service_type_hash],
  })?;

  // Update medium of exchange links using the mediums_of_exchange zome
  update_medium_of_exchange_links(UpdateMediumOfExchangeLinksInput {
    action_hash: OriginalActionHash(updated_request_hash.clone()),
    entity: "request".to_string(),
    new_medium_of_exchange_hashes: current_request.medium_of_exchange_hashes.clone(),
  })?;

  let record = get(updated_request_hash.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the newly updated Request".to_string()),
  )?;

  Ok(record)
}

#[hdk_extern]
pub fn delete_request(original_action_hash: ActionHash) -> ExternResult<bool> {
  // A client may hold a revision. Every link this removes points at the chain root, so
  // from a revision none matched and the deleted request stayed listed.
  // A delete does not go ahead on a guess: if the chain cannot be walked to its root, it
  // fails.
  let original_action_hash = find_original_action_hash(original_action_hash)?.0;
  let original_record = get(original_action_hash.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the original request".to_string()),
  )?;
  let agent_pubkey = agent_info()?.agent_initial_pubkey;

  // Only the creator tombstones their request, and validation holds that too
  // (#234). Removal by a role holder, which records who and why, comes with the
  // organisation lists; until then an administrator archives it.
  let author = original_record.action().author().clone();
  if author != agent_pubkey {
    return Err(UsersError::NotAuthor.into());
  }

  // The request's update links, and with them every revision of it. Read before anything
  // is removed: each edit links its service type and mediums from the new revision and
  // moves the active list to it, so all of them are cleaned up below, not only the root.
  let update_links = get_update_links(original_action_hash.clone(), LinkTypes::RequestUpdates)?;
  let revisions = chain_hashes(&original_action_hash, &update_links);

  // Delete all requests links
  let path = Path::from("requests");
  let path_hash = path.path_entry_hash()?;
  let link_type_filter = LinkTypes::AllRequests
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let requests_links = get_links(
    LinkQuery::new(path_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  for link in requests_links {
    if let Some(hash) = link.target.clone().into_action_hash() {
      if hash == original_action_hash {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  // Delete user links
  let link_type_filter = LinkTypes::RequestCreator
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let user_links = get_links(
    LinkQuery::new(original_action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  for link in user_links {
    // Get the user hash
    if let Some(user_hash) = link.target.clone().into_action_hash() {
      // Find and delete the UserRequests link
      let link_type_filter = LinkTypes::UserRequests
        .try_into_filter()
        .map_err(|e| CommonError::LinkError(e.to_string()))?;
      let user_requests_links = get_links(
        LinkQuery::new(user_hash.clone(), link_type_filter),
        GetStrategy::Network,
      )?;

      for user_link in user_requests_links {
        if let Some(hash) = user_link.target.clone().into_action_hash() {
          if hash == original_action_hash {
            delete_link(user_link.create_link_hash, GetOptions::default())?;
            break;
          }
        }
      }

      // Delete the RequestCreator link
      delete_link(link.create_link_hash, GetOptions::default())?;
    }
  }

  let link_type_filter = LinkTypes::RequestOrganization
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let org_links = get_links(
    LinkQuery::new(original_action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  // Delete RequestOrganization links
  for link in org_links {
    // Get the organization hash
    if let Some(org_hash) = link.target.clone().into_action_hash() {
      // Find and delete the OrganizationRequests link
      let link_type_filter = LinkTypes::OrganizationRequests
        .try_into_filter()
        .map_err(|e| CommonError::LinkError(e.to_string()))?;
      let org_requests_links = get_links(
        LinkQuery::new(org_hash.clone(), link_type_filter),
        GetStrategy::Network,
      )?;

      for org_link in org_requests_links {
        if let Some(hash) = org_link.target.clone().into_action_hash() {
          if hash == original_action_hash {
            delete_link(org_link.create_link_hash, GetOptions::default())?;
            break;
          }
        }
      }

      // Delete the RequestOrganization link
      delete_link(link.create_link_hash, GetOptions::default())?;
    }
  }

  // Delete service type and medium of exchange links, from the root and from each
  // revision, which an edit links from.
  for revision in &revisions {
    delete_all_service_type_links_for_entity(GetServiceTypeForEntityInput {
      original_action_hash: OriginalActionHash(revision.clone()),
      entity: "request".to_string(),
    })?;
    delete_all_medium_of_exchange_links_for_entity(GetMediumOfExchangeForEntityInput {
      original_action_hash: OriginalActionHash(revision.clone()),
      entity: "request".to_string(),
    })?;
  }

  // The update chain's links stay: the records they join stay on the DHT, and
  // an administrator's edit wrote some of them. Only the creator's own active
  // list link goes.
  let active_path_hash = Path::from("requests.active").path_entry_hash()?;
  let active_filter = LinkTypes::ActiveRequests
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  for link in get_links(LinkQuery::new(active_path_hash, active_filter), GetStrategy::Network)? {
    if link.target.clone().into_action_hash() == Some(original_action_hash.clone()) {
      delete_link(link.create_link_hash, GetOptions::default())?;
    }
  }

  // The active and archived lists. An edit moves the active link to the newest
  // revision, so after one it points at no hash the links above are matched on, and
  // the deleted request stayed in the active list.
  for (path, link_type) in [
    ("requests.active", LinkTypes::ActiveRequests),
    ("requests.archived", LinkTypes::ArchivedRequests),
  ] {
    let link_type_filter = link_type
      .try_into_filter()
      .map_err(|e| CommonError::LinkError(e.to_string()))?;
    let status_links = get_links(
      LinkQuery::new(Path::from(path).path_entry_hash()?, link_type_filter),
      GetStrategy::Network,
    )?;
    for link in status_links {
      if let Some(hash) = link.target.clone().into_action_hash() {
        if revisions.contains(&hash) {
          delete_link(link.create_link_hash, GetOptions::default())?;
        }
      }
    }
  }

  // Finally delete the request: each revision, so none is read on its own once the root
  // is gone, then the root.
  delete_chain(&revisions)?;

  Ok(true)
}

#[hdk_extern]
pub fn archive_request(original_action_hash: ActionHash) -> ExternResult<bool> {
  // Clients routinely hold a mid-chain Update hash (lists show the latest revision),
  // and the update link below must hang off the chain root like update_request's does,
  // or get_latest_request_record from the root never sees the archived revision.
  let original_action_hash = resolve_chain_root(original_action_hash);
  // Get the latest request record (follows update chain)
  let latest_record = get_latest_request_record(original_action_hash.clone())?.ok_or(
    CommonError::EntryNotFound("Could not find the request".to_string()),
  )?;
  let agent_pubkey = agent_info()?.agent_initial_pubkey;

  // Check if the agent is the author or an administrator. The author is the
  // request's creator, as the validator reads it, not the latest revision's.
  let creator_record = get(
    resolve_chain_root(original_action_hash.clone()),
    GetOptions::default(),
  )?
  .ok_or(CommonError::EntryNotFound(
    "Could not find the original request".to_string(),
  ))?;
  let author = creator_record.action().author().clone();
  let is_author = author == agent_pubkey;
  let is_admin = check_if_agent_is_administrator(agent_pubkey.clone())?;

  if !is_author && !is_admin {
    return Err(UsersError::NotAuthor.into());
  }

  // Get the current request
  let current_request: Request = latest_record
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?
    .ok_or(CommonError::EntryNotFound(
      "Could not deserialize request entry".to_string(),
    ))?;

  // Update the request with archived status
  let mut updated_request = current_request.clone();
  updated_request.status = ListingStatus::Archived;
  // The creator needs no grant; an admin carries theirs, not the last writer's.
  updated_request.grant = if is_author {
    None
  } else {
    Some(require_grant(Ability::Administer, None)?)
  };

  // Create update entry - use the LATEST action hash as previous
  let latest_action_hash = latest_record.signed_action.hashed.hash.clone();
  let updated_request_hash = update_entry(latest_action_hash.clone(), &updated_request)?;

  // The active list keeps its link; readers see the archived status and leave
  // the request out (#234).

  // Create new link in the archived path
  let archived_path = Path::from("requests.archived");
  let archived_path_hash = archived_path.path_entry_hash()?;
  create_link(
    archived_path_hash.clone(),
    updated_request_hash.clone(),
    LinkTypes::ArchivedRequests,
    (),
  )?;

  // Create link to track the update, anchored at the chain root like every
  // other revision.
  create_link(
    resolve_chain_root(original_action_hash.clone()),
    updated_request_hash.clone(),
    LinkTypes::RequestUpdates,
    (),
  )?;

  Ok(true)
}

#[hdk_extern]
pub fn get_my_listings(user_hash: ActionHash) -> ExternResult<Vec<Record>> {
  get_user_requests(user_hash)
}

#[hdk_extern]
pub fn get_requests_by_tag(tag: String) -> ExternResult<Vec<Record>> {
  use utils::external_local_call;

  // Call service_types zome to get service types with this tag
  let service_type_records: Vec<Record> =
    external_local_call("get_service_types_by_tag", "service_types", tag)?;

  // For each service type, get all requests that use it
  let mut all_requests = Vec::new();
  let mut seen_hashes = std::collections::HashSet::new();

  for service_type_record in service_type_records {
    let service_type_hash = service_type_record.signed_action.hashed.hash;

    // Call service_types zome to get requests for this service type
    let requests: Vec<Record> = external_local_call(
      "get_requests_for_service_type",
      "service_types",
      service_type_hash,
    )
    .unwrap_or_else(|_| Vec::new()); // Skip errors gracefully

    // Add to our collection, avoiding duplicates
    for request in requests {
      let request_hash = request.signed_action.hashed.hash.clone();
      if !seen_hashes.contains(&request_hash) {
        seen_hashes.insert(request_hash);
        all_requests.push(request);
      }
    }
  }

  Ok(all_requests)
}
