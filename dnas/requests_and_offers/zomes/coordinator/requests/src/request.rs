use hdk::prelude::*;
use utils::weeks;
use requests_integrity::*;
use utils::{
  errors::{AdministrationError, CommonError, UsersError},
  grants::{can_i, can_i_to_remove, require_grant, Ability},
  listing_authority::{creator_grant_while_out, latest_revision, refuse_while_organisation_out},
  resolve_chain_root, EntityActionHash, MediumOfExchangeLinkInput, OriginalActionHash, PreviousActionHash,
  ServiceTypeLinkInput, UpdateMediumOfExchangeLinksInput, UpdateServiceTypeLinksInput,
};

use crate::external_calls::{
  check_if_entity_is_accepted,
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

/// The creator of a request: the author of its chain's root.
fn request_creator(any_revision: &ActionHash) -> ExternResult<AgentPubKey> {
  let root = get(resolve_chain_root(any_revision.clone()), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the original request".to_string()),
  )?;
  Ok(root.action().author().clone())
}

/// The grant someone other than the creator carries to change a request: an
/// administrator's, or ManageListings for its organisation (rulings 38, 52). The
/// creator carries none. Validation holds the same rule.
fn grant_to_change(is_creator: bool, organization: &Option<ActionHash>) -> ExternResult<Option<ActionHash>> {
  if is_creator {
    return creator_grant_while_out(organization);
  }
  if let Some(grant) = can_i(Ability::Administer, None)? {
    return Ok(Some(grant));
  }
  if let Some(org) = organization {
    if let Some(grant) = can_i(Ability::ManageListings, Some(org.clone()))? {
      return Ok(Some(grant));
    }
  }
  Err(UsersError::NotAuthor.into())
}

/// The grant someone other than the creator carries to remove or restore a
/// request: ModerateListings, or ManageListings for its organisation (ruling 53).
fn grant_to_moderate(is_creator: bool, organization: &Option<ActionHash>, removing: bool) -> ExternResult<Option<ActionHash>> {
  if is_creator {
    // The creator's own removal needs no grant and counts while the organisation is out.
    return if removing { Ok(None) } else { creator_grant_while_out(organization) };
  }
  if let Some(grant) = can_i(Ability::ModerateListings, None)? {
    return Ok(Some(grant));
  }
  if let Some(org) = organization {
    // A removal is the one change a coordinator makes while the organisation is out.
    let grant = if removing {
      can_i_to_remove(Ability::ManageListings, Some(org.clone()))?
    } else {
      can_i(Ability::ManageListings, Some(org.clone()))?
    };
    if let Some(grant) = grant {
      return Ok(Some(grant));
    }
  }
  Err(UsersError::NotAuthor.into())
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
  // Posted for an organisation: the entry names it, by its original record, with
  // the poster's grant to post there, and both stay for good (ruling 29).
  let organization = input.organization.clone().map(resolve_chain_root);
  // No new listing for an organisation that is suspended or closed: asked before the
  // grant, which would not count then either, so the refusal says why.
  refuse_while_organisation_out(&organization, true)?;
  request.organization_grant = match &organization {
    Some(org) => Some(
      can_i(Ability::PostForOrganisation, Some(org.clone()))?
        .ok_or(AdministrationError::Unauthorized)?,
    ),
    None => None,
  };
  request.organization = organization.clone();
  request.status = ListingStatus::Active;
  request.status_reason = None;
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

  // The active list: the bucket of the week it was created in (#626).
  index_in_its_week(&request_hash, record.action().timestamp())?;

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

  if let Some(org) = organization {
    create_link(
      org.clone(),
      request_hash.clone(),
      LinkTypes::OrganizationRequests,
      (),
    )?;
    create_link(
      request_hash.clone(),
      org,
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
  // Listings are removed by status, never deleted (validation refuses a delete), so
  // there is no tombstone to look for: a removed listing reads as its removal.
  let latest_action_hash = latest_request_action_hash(original_action_hash)?;
  get(latest_action_hash, GetOptions::default())
}

/// The hash of the latest revision of a request: a removal no restore follows, else the newest
/// `RequestUpdates` target, else the original hash when it was never updated.
fn latest_request_action_hash(original_action_hash: ActionHash) -> ExternResult<ActionHash> {
  let link_type_filter = LinkTypes::RequestUpdates
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(
    LinkQuery::new(original_action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  // A removal no restore follows stands over any newer link (stewarding step 3).
  latest_revision(original_action_hash, &links)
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

/// The active list's name: its buckets are `requests.active.w{n}` (#626).
const ACTIVE: &str = "requests.active";

/// Links a new request from the bucket of the week it was created in, and lists that
/// bucket on the index of weeks if this node doesn't already see it there. Two
/// members posting first in a week at once write two week links; readers keep one.
fn index_in_its_week(request_hash: &ActionHash, created_at: Timestamp) -> ExternResult<()> {
  let week = weeks::week_of(created_at);
  let bucket = weeks::bucket_hash(ACTIVE, week)?;
  create_link(bucket.clone(), request_hash.clone(), LinkTypes::ActiveRequests, ())?;
  let index = weeks::weeks_hash(ACTIVE)?;
  let filter = LinkTypes::RequestWeeks
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let listed = get_links(LinkQuery::new(index.clone(), filter), GetStrategy::Local)?;
  if !listed.iter().any(|link| weeks::week_from_tag(&link.tag) == Some(week)) {
    create_link(index, bucket, LinkTypes::RequestWeeks, weeks::week_tag(week))?;
  }
  Ok(())
}

/// Every active-list link, from each real week's bucket, newest week first. A week
/// before the first one, or starting more than an hour ahead of this node's clock,
/// is skipped, and so is a link dated more than an hour ahead: validation has no
/// clock, so only a reader can leave out what a modified client dated ahead (#626).
fn active_links() -> ExternResult<Vec<Link>> {
  let now = sys_time()?;
  let filter = LinkTypes::RequestWeeks
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let index = get_links(LinkQuery::new(weeks::weeks_hash(ACTIVE)?, filter), GetStrategy::Network)?;
  let mut links = Vec::new();
  for week in weeks::weeks_to_read(index.iter().filter_map(|link| weeks::week_from_tag(&link.tag)), now) {
    let filter = LinkTypes::ActiveRequests
      .try_into_filter()
      .map_err(|e| CommonError::LinkError(e.to_string()))?;
    links.extend(
      get_links(LinkQuery::new(weeks::bucket_hash(ACTIVE, week)?, filter), GetStrategy::Network)?
        .into_iter()
        .filter(|link| !weeks::dated_ahead(link.timestamp, now)),
    );
  }
  Ok(links)
}

#[hdk_extern]
pub fn get_active_requests(_: ()) -> ExternResult<Vec<Record>> {
  let links = active_links()?;
  // Resolve the LATEST record per link target so edits are visible on list
  // surfaces (Bug 4 fix).
  // Archived requests keep their link; their status leaves them out (#234).
  // A listing of an organisation that is not accepted leaves the public lists.
  Ok(utils::listing_authority::keep_public(
    get_latest_request_records(links)?
      .into_iter()
      .filter(|record| {
        let request: Option<Request> = record.entry().to_app_option().ok().flatten();
        request.map(|l| l.status == ListingStatus::Active).unwrap_or(false)
      })
      .collect(),
  ))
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
  // This list alone links to the archived revision, not the chain root. Update
  // links hang off the root, so from the revision none were found and it came back
  // as the latest: an archived listing removed afterwards stayed listed as archived.
  let links: Vec<Link> = links
    .into_iter()
    .map(|mut link| {
      if let Some(revision) = link.target.clone().into_action_hash() {
        link.target = resolve_chain_root(revision).into();
      }
      link
    })
    .collect();
  // Archived only: a removed request leaves every public list (ruling 51).
  // A listing of an organisation that is not accepted leaves the public lists.
  Ok(utils::listing_authority::keep_public(
    get_latest_request_records(links)?
      .into_iter()
      .filter(|record| {
        let listing: Option<Request> = record.entry().to_app_option().ok().flatten();
        listing.map(|l| l.status == ListingStatus::Archived).unwrap_or(false)
      })
      .collect(),
  ))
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

  // Each request's latest revision, as every other list reads it, leaving out a
  // removed one (ruling 51). While the organisation is out, only its own people see
  // its listings here (to remove them); a listing posted while it was out, nobody.
  Ok(utils::listing_authority::keep_for_organisation_page(
    get_latest_request_records(links)?
      .into_iter()
      .filter(|record| {
        let listing: Option<Request> = record.entry().to_app_option().ok().flatten();
        listing.map(|l| l.status != ListingStatus::Removed).unwrap_or(false)
      })
      .collect(),
    &organization_hash,
  ))
}

#[hdk_extern]
pub fn get_request_creator(request_hash: ActionHash) -> ExternResult<Option<ActionHash>> {
  // The creator link hangs from the chain root. The app often holds a later
  // revision's hash, which carries no such link, and taking the creator from that
  // revision's author instead names whoever last changed the request (#692).
  let request_hash = resolve_chain_root(request_hash);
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
  // The link hangs off the chain root; a client may hold a revision (#229).
  let request_hash = resolve_chain_root(request_hash);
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
  // Someone else's profile shows them as a public list does; your own (My Listings)
  // shows them all, so you can remove one while its organisation is out.
  let viewer_is_owner = get_agent_user(agent_info()?.agent_initial_pubkey)?
    .iter()
    .any(|link| link.target.clone().into_action_hash().as_ref() == Some(&user_hash));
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
  Ok(utils::listing_authority::keep_for_viewer(filtered, viewer_is_owner))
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

/// A member's own removed requests, for their My Listings, where they can restore
/// one they removed themselves (ruling 51). The records are public, as every
/// listing is; public lists leave them out.
#[hdk_extern]
pub fn get_user_removed_requests(user_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let all_requests = get_user_requests(user_hash)?;
  let filtered = all_requests
    .into_iter()
    .filter(|record| {
      // get_user_requests returns each request's latest revision already. Reading it again
      // walked each chain back to its root, once per request.
      let request: Result<Request, _> = record.clone().try_into();
      matches!(request, Ok(request) if request.status == ListingStatus::Removed)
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
  let _original_record = get(input.original_action_hash.0.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the original request".to_string()),
  )?;
  let agent_pubkey = agent_info()?.agent_initial_pubkey;
  // The creator is the chain root's author, as the validator reads it: the
  // client's "original" may be a revision someone else wrote.
  let is_author = request_creator(&input.original_action_hash.0)? == agent_pubkey;

  // The latest revision: what this update replaces and what its rules read.
  let latest_record = get_latest_request_record(resolve_chain_root(input.original_action_hash.0.clone()))?
    .ok_or(CommonError::EntryNotFound("Could not find the request".to_string()))?;
  let current_request: Request = latest_record
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?
    .ok_or(CommonError::EntryNotFound(
      "Could not deserialize request entry".to_string(),
    ))?;
  if current_request.status == ListingStatus::Removed {
    return Err(CommonError::InvalidData(
      "This request was removed; restore it before changing it".to_string(),
    )
    .into());
  }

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
  // The organisation, its grant and the status are not this call's to change.
  updated_request.organization = current_request.organization.clone();
  updated_request.organization_grant = current_request.organization_grant.clone();
  updated_request.status = current_request.status.clone();
  updated_request.status_reason = current_request.status_reason.clone();
  refuse_while_organisation_out(&current_request.organization, false)?;
  updated_request.grant = grant_to_change(is_author, &current_request.organization)?;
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

/// Input to `remove_request` and `restore_request`.
#[derive(Serialize, Deserialize, Debug)]
pub struct RequestStatusInput {
  /// Any revision of the request; the chain root is worked out from it.
  pub original_action_hash: ActionHash,
  /// Why. Required when someone other than the creator removes or restores it.
  #[serde(default)]
  pub reason: Option<String>,
}

/// Moves a request to `to`, with a reason, changing nothing else, as a new
/// revision. The status rules (who, and with what reason) are validation's.
fn set_request_status(input: RequestStatusInput, from_removed: bool, to: ListingStatus) -> ExternResult<Record> {
  let root = resolve_chain_root(input.original_action_hash);
  let latest_record = get_latest_request_record(root.clone())?
    .ok_or(CommonError::EntryNotFound("Could not find the request".to_string()))?;
  let current: Request = latest_record
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?
    .ok_or(CommonError::EntryNotFound("Could not deserialize request entry".to_string()))?;
  if (current.status == ListingStatus::Removed) != from_removed {
    return Err(CommonError::InvalidData(if from_removed {
      "Only a removed request can be restored".to_string()
    } else {
      "This request is already removed".to_string()
    })
    .into());
  }
  let is_author = request_creator(&root)? == agent_info()?.agent_initial_pubkey;
  let reason = input.reason.map(|r| r.trim().to_string()).filter(|r| !r.is_empty());
  if !is_author && reason.is_none() {
    return Err(CommonError::InvalidData(
      "Removing or restoring a listing someone else posted needs a reason".to_string(),
    )
    .into());
  }
  let mut updated = current.clone();
  updated.status = to;
  updated.status_reason = reason;
  if from_removed {
    refuse_while_organisation_out(&current.organization, false)?;
  }
  updated.grant = grant_to_moderate(is_author, &current.organization, !from_removed)?;
  let updated_hash = update_entry(latest_record.signed_action.hashed.hash.clone(), &updated)?;
  // The lists keep their links; readers leave a removed request out (ruling 51).
  create_link(root, updated_hash.clone(), LinkTypes::RequestUpdates, ())?;
  get(updated_hash, GetOptions::default())?
    .ok_or(CommonError::EntryNotFound("Could not find the updated request".to_string()).into())
}

/// Removes a request: hidden from every public list, kept with who removed it and
/// why, and shown to its creator. Nothing is erased (ruling 51). Its creator removes
/// it with or without a reason; anyone else needs ModerateListings, or
/// ManageListings for its organisation, and a reason.
#[hdk_extern]
pub fn remove_request(input: RequestStatusInput) -> ExternResult<Record> {
  set_request_status(input, false, ListingStatus::Removed)
}

/// Restores a removed request to active. Whoever could remove it restores it, with a
/// reason; a creator restores only a removal they made themselves.
#[hdk_extern]
pub fn restore_request(input: RequestStatusInput) -> ExternResult<Record> {
  set_request_status(input, true, ListingStatus::Active)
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
  let is_author = request_creator(&original_action_hash)? == agent_info()?.agent_initial_pubkey;

  // Get the current request
  let current_request: Request = latest_record
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?
    .ok_or(CommonError::EntryNotFound(
      "Could not deserialize request entry".to_string(),
    ))?;

  // Update the request with archived status
  if current_request.status == ListingStatus::Removed {
    return Err(CommonError::InvalidData(
      "This request was removed; restore it before archiving it".to_string(),
    )
    .into());
  }
  let mut updated_request = current_request.clone();
  updated_request.status = ListingStatus::Archived;
  // The creator needs no grant; an admin carries theirs, not the last writer's.
  refuse_while_organisation_out(&current_request.organization, false)?;
  updated_request.grant = grant_to_change(is_author, &current_request.organization)?;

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
