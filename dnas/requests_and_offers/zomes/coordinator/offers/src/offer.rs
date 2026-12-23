use hdk::prelude::*;
use offers_integrity::*;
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
  get_agent_user, link_to_medium_of_exchange, link_to_service_type,
  update_medium_of_exchange_links, update_service_type_links,
};

#[derive(Debug, Serialize, Deserialize)]
pub struct OfferInput {
  offer: Offer,
  organization: Option<ActionHash>,
  /// A listing names one service. The plural lives on the agreement, as
  /// several Commitments, not on the listing.
  service_type_hash: ActionHash,
  medium_of_exchange_hashes: Vec<ActionHash>,
}

#[hdk_extern]
pub fn create_offer(input: OfferInput) -> ExternResult<Record> {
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
  let mut offer = input.offer;
  offer.grant = Some(grant);
  let offer_hash = create_entry(&EntryTypes::Offer(offer))?;

  let record = get(offer_hash.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the newly created offer".to_string()),
  )?;

  // Create link from offers.active path
  let path = Path::from("offers.active");
  let path_hash = path.path_entry_hash()?;
  create_link(
    path_hash.clone(),
    offer_hash.clone(),
    LinkTypes::ActiveOffers,
    (),
  )?;

  // Get user profile links to link the offer
  let user_profile_links = get_agent_user(agent_info()?.agent_initial_pubkey)?;

  // Bidirectional link to the creator's user profile
  if !user_profile_links.is_empty() {
    create_link(
      user_profile_links[0].target.clone(),
      offer_hash.clone(),
      LinkTypes::UserOffers,
      (),
    )?;
    create_link(
      offer_hash.clone(),
      user_profile_links[0].target.clone(),
      LinkTypes::OfferCreator,
      (),
    )?;
  }

  // Bidirectional link to the organization if their is one
  if input.organization.is_some() {
    create_link(
      input.organization.clone().unwrap(),
      offer_hash.clone(),
      LinkTypes::OrganizationOffers,
      (),
    )?;
    create_link(
      offer_hash.clone(),
      input.organization.clone().unwrap(),
      LinkTypes::OfferOrganization,
      (),
    )?;
  }

  // Create the bidirectional link to this listing's service type
  link_to_service_type(ServiceTypeLinkInput {
    service_type_hash: OriginalActionHash(input.service_type_hash),
    action_hash: OriginalActionHash(offer_hash.clone()),
    entity: "offer".to_string(),
  })?;

  // Create bidirectional links to mediums of exchange
  for medium_of_exchange_hash in input.medium_of_exchange_hashes {
    link_to_medium_of_exchange(MediumOfExchangeLinkInput {
      medium_of_exchange_hash: OriginalActionHash(medium_of_exchange_hash),
      action_hash: OriginalActionHash(offer_hash.clone()),
      entity: "offer".to_string(),
    })?;
  }

  Ok(record)
}

#[hdk_extern]
pub fn get_offer(action_hash: ActionHash) -> ExternResult<Option<Record>> {
  get(action_hash, GetOptions::default())
}

#[hdk_extern]
pub fn get_latest_offer_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>> {
  // A client may hold a revision: the update links hang off the chain root, and from a
  // revision none are found, so the revision came back as if it were the latest (#229).
  let original_action_hash = resolve_chain_root(original_action_hash);
  let latest_action_hash = latest_offer_action_hash(original_action_hash)?;
  get(latest_action_hash, GetOptions::default())
}

/// The hash of the latest revision of an offer: the newest `OfferUpdates` target, or the
/// original hash when it was never updated.
fn latest_offer_action_hash(original_action_hash: ActionHash) -> ExternResult<ActionHash> {
  let link_type_filter = LinkTypes::OfferUpdates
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
      .ok_or(CommonError::ActionHashNotFound("offer".to_string()))?,
    None => original_action_hash,
  })
}

/// Resolve each link target to its latest revision, then fetch them all in one batched
/// `get` (#186). A target whose update links cannot be read is skipped rather than failing
/// the whole list (#233); targets that are not found are dropped, as before #184. A fetch
/// error on any one record still fails the batch, which is also the pre-#184 contract.
fn get_latest_offer_records(links: Vec<Link>) -> ExternResult<Vec<Record>> {
  let get_input: Vec<GetInput> = links
    .into_iter()
    .filter_map(|link| link.target.into_action_hash())
    .filter_map(|original_action_hash| {
      latest_offer_action_hash(original_action_hash.clone())
        .inspect_err(|err| warn!("Skipping offer {original_action_hash} in a list: {err:?}"))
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
pub fn get_latest_offer(original_action_hash: ActionHash) -> ExternResult<Offer> {
  let record =
    get_latest_offer_record(original_action_hash.clone())?.ok_or(CommonError::EntryNotFound(
      format!("Offer not found for action hash: {}", original_action_hash),
    ))?;

  record
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?
    .ok_or(CommonError::EntryNotFound("Could not deserialize offer entry".to_string()).into())
}

#[hdk_extern]
pub fn get_active_offers(_: ()) -> ExternResult<Vec<Record>> {
  let path = Path::from("offers.active");
  let path_hash = path.path_entry_hash()?;
  let link_type_filter = LinkTypes::ActiveOffers
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(path_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  // Resolve the LATEST record per link target so edits are visible on list
  // surfaces (Bug 4 fix).
  //
  // Note which invariant this surface follows: update_offer ROTATES the
  // ActiveOffers link, deleting the one at previous_hash and creating one at
  // the new revision, so the target read here is already the tip. The resolve
  // is still the right shape, because it is what makes the non-rotating
  // surfaces correct (UserOffers and the archived path stay anchored at the
  // Create), and one shape across all three is what stops them drifting apart.
  get_latest_offer_records(links)
}

#[hdk_extern]
pub fn get_archived_offers(_: ()) -> ExternResult<Vec<Record>> {
  let path = Path::from("offers.archived");
  let path_hash = path.path_entry_hash()?;
  let link_type_filter = LinkTypes::ArchivedOffers
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(path_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  get_latest_offer_records(links)
}

#[hdk_extern]
pub fn get_user_offers(user_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let link_type_filter = LinkTypes::UserOffers
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  // NOTE: Using GetStrategy::Local here since this is called by get_my_listings
  // which should only return the user's own offers from their local source chain
  let links = get_links(
    LinkQuery::new(user_hash.clone(), link_type_filter),
    GetStrategy::Local,
  )?;
  get_latest_offer_records(links)
}

#[hdk_extern]
pub fn get_organization_offers(organization_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let link_type_filter = LinkTypes::OrganizationOffers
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
        .ok_or(CommonError::ActionHashNotFound("offer".to_string()))
        .map(|hash| GetInput::new(hash, GetOptions::default()))
    })
    .collect::<Result<Vec<GetInput>, CommonError>>()?;

  let records = HDK.with(|hdk| hdk.borrow().get(get_input))?;
  let records: Vec<Record> = records.into_iter().flatten().collect();
  Ok(records)
}

#[hdk_extern]
pub fn get_offer_creator(offer_hash: ActionHash) -> ExternResult<Option<ActionHash>> {
  let link_type_filter = LinkTypes::OfferCreator
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(offer_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  if links.is_empty() {
    Ok(None)
  } else {
    Ok(Some(links[0].target.clone().into_action_hash().ok_or(
      CommonError::ActionHashNotFound("offer creator".to_string()),
    )?))
  }
}

#[hdk_extern]
pub fn get_offer_organization(offer_hash: ActionHash) -> ExternResult<Option<ActionHash>> {
  let link_type_filter = LinkTypes::OfferOrganization
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(offer_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  if links.is_empty() {
    Ok(None)
  } else {
    Ok(Some(links[0].target.clone().into_action_hash().ok_or(
      CommonError::ActionHashNotFound("offer organization".to_string()),
    )?))
  }
}

#[hdk_extern]
pub fn get_user_active_offers(user_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let all_offers = get_user_offers(user_hash)?;
  let filtered = all_offers
    .into_iter()
    .filter(|record| {
      // get_user_offers returns each offer's latest revision already. Reading it again
      // walked each chain back to its root, once per offer.
      let offer: Result<Offer, _> = record.clone().try_into();
      matches!(offer, Ok(offer) if offer.status == ListingStatus::Active)
    })
    .collect();
  Ok(filtered)
}

#[hdk_extern]
pub fn get_user_archived_offers(user_hash: ActionHash) -> ExternResult<Vec<Record>> {
  let all_offers = get_user_offers(user_hash)?;
  let filtered = all_offers
    .into_iter()
    .filter(|record| {
      // get_user_offers returns each offer's latest revision already. Reading it again
      // walked each chain back to its root, once per offer.
      let offer: Result<Offer, _> = record.clone().try_into();
      matches!(offer, Ok(offer) if offer.status == ListingStatus::Archived)
    })
    .collect();
  Ok(filtered)
}

#[derive(Serialize, Deserialize, Debug)]
pub struct UpdateOfferInput {
  pub original_action_hash: OriginalActionHash,
  pub previous_action_hash: PreviousActionHash,
  pub updated_offer: Offer,
  pub service_type_hash: ActionHash,
  pub medium_of_exchange_hashes: Vec<ActionHash>,
}

#[hdk_extern]
pub fn update_offer(input: UpdateOfferInput) -> ExternResult<Record> {
  let original_record = get(input.original_action_hash.0.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the original offer".to_string()),
  )?;
  let agent_pubkey = agent_info()?.agent_initial_pubkey;

  // Check if the agent is the author or an administrator. The author is the
  // offer's creator, as the validator reads it: the client's "original" may be
  // a revision an admin wrote, so read the chain's root.
  let creator_record = get(
    resolve_chain_root(input.original_action_hash.0.clone()),
    GetOptions::default(),
  )?
  .ok_or(CommonError::EntryNotFound(
    "Could not find the original offer".to_string(),
  ))?;
  let author = creator_record.action().author().clone();
  let is_author = author == agent_pubkey;
  let is_admin = check_if_agent_is_administrator(agent_pubkey.clone())?;

  if !is_author && !is_admin {
    return Err(UsersError::NotAuthor.into());
  }

  // Check if offer is archived (archived offers cannot be edited)
  let current_offer: Offer = original_record
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?
    .ok_or(CommonError::EntryNotFound(
      "Could not deserialize offer entry".to_string(),
    ))?;

  if current_offer.status == ListingStatus::Archived {
    return Err(CommonError::CannotUpdateArchived("offer".to_string()).into());
  }

  let previous_hash = input.previous_action_hash.0.clone();
  // The creator needs no grant; an admin carries theirs. Never the client's.
  let mut updated_offer = input.updated_offer;
  updated_offer.grant = if is_author {
    None
  } else {
    Some(require_grant(Ability::Administer, None)?)
  };
  let updated_offer_hash = update_entry(input.previous_action_hash.into(), &updated_offer)?;

  // Update the ActiveOffers link in "offers.active" to point to the new record.
  // create_offer uses Path::from("offers.active") + LinkTypes::ActiveOffers, so
  // we must use the same path and link type here, or get_active_offers will keep
  // returning the original (pre-edit) record.
  let active_path = Path::from("offers.active");
  let active_path_hash = active_path.path_entry_hash()?;
  let active_link_filter = LinkTypes::ActiveOffers
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let active_links = get_links(
    LinkQuery::new(active_path_hash.clone(), active_link_filter),
    GetStrategy::Local,
  )?;

  // Find and remove the link pointing to the current (previous) hash
  for link in active_links {
    if let Some(hash) = link.target.clone().into_action_hash() {
      if hash == previous_hash {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  // Create new ActiveOffers link pointing to the updated record
  create_link(
    active_path_hash.clone(),
    updated_offer_hash.clone(),
    LinkTypes::ActiveOffers,
    (),
  )?;

  // Create the update tracking link (root -> updated, for get_latest_offer_record).
  // Anchored at the chain root, not at the caller's "original": the ActiveOffers
  // path link rotates to the newest revision, so after one edit the client's idea
  // of "original" IS a revision. Anchoring there would hide the second edit from
  // every non-rotating surface, UserOffers and the archived path among them.
  create_link(
    resolve_chain_root(input.original_action_hash.0),
    updated_offer_hash.clone(),
    LinkTypes::OfferUpdates,
    (),
  )?;

  // Update service type links using the service_types zome
  update_service_type_links(UpdateServiceTypeLinksInput {
    action_hash: OriginalActionHash(updated_offer_hash.clone()),
    entity: "offer".to_string(),
    // The shared link machinery stays plural: users carry several skills.
    new_service_type_hashes: vec![input.service_type_hash],
  })?;

  // Update medium of exchange links using the mediums_of_exchange zome
  update_medium_of_exchange_links(UpdateMediumOfExchangeLinksInput {
    action_hash: OriginalActionHash(updated_offer_hash.clone()),
    entity: "offer".to_string(),
    new_medium_of_exchange_hashes: input.medium_of_exchange_hashes,
  })?;

  let record = get(updated_offer_hash.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the newly updated Offer".to_string()),
  )?;

  Ok(record)
}

#[hdk_extern]
pub fn delete_offer(original_action_hash: ActionHash) -> ExternResult<bool> {
  // A client may hold a revision. Every link this removes points at the chain root, so
  // from a revision none matched and the deleted offer stayed listed. A delete does not
  // go ahead on a guess: if the chain cannot be walked to its root, it fails.
  let original_action_hash = find_original_action_hash(original_action_hash)?.0;
  let original_record = get(original_action_hash.clone(), GetOptions::default())?.ok_or(
    CommonError::EntryNotFound("Could not find the original offer".to_string()),
  )?;
  let agent_pubkey = agent_info()?.agent_initial_pubkey;

  // Check if the agent is the author or an administrator
  let author = original_record.action().author().clone();
  let is_author = author == agent_pubkey;
  let is_admin = check_if_agent_is_administrator(agent_pubkey.clone())?;

  if !is_author && !is_admin {
    return Err(UsersError::NotAuthor.into());
  }

  // The offer's update links, and with them every revision of it. Read before anything
  // is removed: each edit links its service type and mediums from the new revision and
  // moves the active list to it, so all of them are cleaned up below, not only the root.
  let update_links = get_update_links(original_action_hash.clone(), LinkTypes::OfferUpdates)?;
  let revisions = chain_hashes(&original_action_hash, &update_links);

  // Delete all offers links
  let path = Path::from("offers");
  let path_hash = path.path_entry_hash()?;
  let link_type_filter = LinkTypes::AllOffers
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let offers_links = get_links(
    LinkQuery::new(path_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  for link in offers_links {
    if let Some(hash) = link.target.clone().into_action_hash() {
      if hash == original_action_hash {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  // Delete user links
  let link_type_filter = LinkTypes::OfferCreator
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let user_links = get_links(
    LinkQuery::new(original_action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  for link in user_links {
    // Get the user hash
    if let Some(user_hash) = link.target.clone().into_action_hash() {
      // Find and delete the UserOffers link
      let link_type_filter = LinkTypes::UserOffers
        .try_into_filter()
        .map_err(|e| CommonError::LinkError(e.to_string()))?;
      let user_offers_links = get_links(
        LinkQuery::new(user_hash.clone(), link_type_filter),
        GetStrategy::Network,
      )?;

      for user_link in user_offers_links {
        if let Some(hash) = user_link.target.clone().into_action_hash() {
          if hash == original_action_hash {
            delete_link(user_link.create_link_hash, GetOptions::default())?;
            break;
          }
        }
      }

      // Delete the OfferCreator link
      delete_link(link.create_link_hash, GetOptions::default())?;
    }
  }

  let link_type_filter = LinkTypes::OfferOrganization
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let org_links = get_links(
    LinkQuery::new(original_action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  // Delete OfferOrganization links
  for link in org_links {
    // Get the organization hash
    if let Some(org_hash) = link.target.clone().into_action_hash() {
      // Find and delete the OrganizationOffers link
      let link_type_filter = LinkTypes::OrganizationOffers
        .try_into_filter()
        .map_err(|e| CommonError::LinkError(e.to_string()))?;
      let org_offers_links = get_links(
        LinkQuery::new(org_hash.clone(), link_type_filter),
        GetStrategy::Network,
      )?;

      for org_link in org_offers_links {
        if let Some(hash) = org_link.target.clone().into_action_hash() {
          if hash == original_action_hash {
            delete_link(org_link.create_link_hash, GetOptions::default())?;
            break;
          }
        }
      }

      // Delete the OfferOrganization link
      delete_link(link.create_link_hash, GetOptions::default())?;
    }
  }

  // Delete service type and medium of exchange links, from the root and from each
  // revision, which an edit links from.
  for revision in &revisions {
    delete_all_service_type_links_for_entity(GetServiceTypeForEntityInput {
      original_action_hash: OriginalActionHash(revision.clone()),
      entity: "offer".to_string(),
    })?;
    delete_all_medium_of_exchange_links_for_entity(GetMediumOfExchangeForEntityInput {
      original_action_hash: OriginalActionHash(revision.clone()),
      entity: "offer".to_string(),
    })?;
  }

  // Delete the update links
  for link in update_links {
    delete_link(link.create_link_hash, GetOptions::default())?;
  }

  // The active and archived lists. An edit moves the active link to the newest
  // revision, so after one it points at no hash the links above are matched on, and
  // the deleted offer stayed in the active list.
  for (path, link_type) in [
    ("offers.active", LinkTypes::ActiveOffers),
    ("offers.archived", LinkTypes::ArchivedOffers),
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

  // Finally delete the offer: each revision, so none is read on its own once the root
  // is gone, then the root.
  delete_chain(&revisions)?;

  Ok(true)
}

#[hdk_extern]
pub fn archive_offer(original_action_hash: ActionHash) -> ExternResult<bool> {
  // Clients routinely hold a mid-chain Update hash (lists show the latest revision),
  // and the update link below must hang off the chain root like update_offer's does,
  // or get_latest_offer_record from the root never sees the archived revision.
  let original_action_hash = resolve_chain_root(original_action_hash);
  // Get the latest offer record (follows update chain)
  let latest_record = get_latest_offer_record(original_action_hash.clone())?.ok_or(
    CommonError::EntryNotFound("Could not find the offer".to_string()),
  )?;
  let agent_pubkey = agent_info()?.agent_initial_pubkey;

  // Check if the agent is the author or an administrator. The author is the
  // offer's creator, as the validator reads it, not the latest revision's.
  let creator_record = get(
    resolve_chain_root(original_action_hash.clone()),
    GetOptions::default(),
  )?
  .ok_or(CommonError::EntryNotFound(
    "Could not find the original offer".to_string(),
  ))?;
  let author = creator_record.action().author().clone();
  let is_author = author == agent_pubkey;
  let is_admin = check_if_agent_is_administrator(agent_pubkey.clone())?;

  if !is_author && !is_admin {
    return Err(UsersError::NotAuthor.into());
  }

  // Get the current offer
  let current_offer: Offer = latest_record
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?
    .ok_or(CommonError::EntryNotFound(
      "Could not deserialize offer entry".to_string(),
    ))?;

  // Update the offer with archived status
  let mut updated_offer = current_offer.clone();
  updated_offer.status = ListingStatus::Archived;
  // The creator needs no grant; an admin carries theirs, not the last writer's.
  updated_offer.grant = if is_author {
    None
  } else {
    Some(require_grant(Ability::Administer, None)?)
  };

  // Create update entry - use the LATEST action hash as previous
  let latest_action_hash = latest_record.signed_action.hashed.hash.clone();
  let updated_offer_hash = update_entry(latest_action_hash.clone(), &updated_offer)?;

  // Move the link from "offers.active" to "offers.archived" path
  // First, remove the link from the active path
  let active_path = Path::from("offers.active");
  let active_path_hash = active_path.path_entry_hash()?;
  let active_link_filter = LinkTypes::ActiveOffers
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let active_links = get_links(
    LinkQuery::new(active_path_hash.clone(), active_link_filter),
    GetStrategy::Local,
  )?;

  // Find and remove the link from active path
  for link in active_links {
    if let Some(hash) = link.target.clone().into_action_hash() {
      if hash == latest_action_hash {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  // Create new link in the archived path
  let archived_path = Path::from("offers.archived");
  let archived_path_hash = archived_path.path_entry_hash()?;
  create_link(
    archived_path_hash.clone(),
    updated_offer_hash.clone(),
    LinkTypes::ArchivedOffers,
    (),
  )?;

  // Create link to track the update (from original to new)
  create_link(
    original_action_hash.clone(),
    updated_offer_hash.clone(),
    LinkTypes::OfferUpdates,
    (),
  )?;

  Ok(true)
}

#[hdk_extern]
pub fn get_my_listings(user_hash: ActionHash) -> ExternResult<Vec<Record>> {
  get_user_offers(user_hash)
}

/// The offers a service type lists, given the targets of its links: each listing once, as
/// its latest revision, and only while it is active (#633).
///
/// Every create and every edit links the service type to the action it just wrote, and an
/// edit leaves the links of the revisions before it in place, so one listing is reached
/// through several targets, and through a type it no longer names if an edit changed it.
/// A target counts only when it is its listing's latest revision: that keeps one entry per
/// listing and drops the stale type. An archive writes a revision with no service type link,
/// so an archived listing has no current target; the status check says so explicitly.
/// A listing whose update links cannot be read is skipped and logged. A target whose root is
/// not reachable yet counts as its own root, so a stale active revision can show until gossip
/// brings the root.
#[hdk_extern]
pub fn get_listed_offers(targets: Vec<ActionHash>) -> ExternResult<Vec<Record>> {
  let mut seen = std::collections::HashSet::new();
  let mut latest_by_root: std::collections::HashMap<ActionHash, Option<ActionHash>> =
    std::collections::HashMap::new();
  let get_input: Vec<GetInput> = targets
    .into_iter()
    .filter(|target| seen.insert(target.clone()))
    .filter(|target| {
      // The update links are read once per listing; the walk back to the root is repeated for
      // each linked revision. `None` records update links that could not be read.
      let root = resolve_chain_root(target.clone());
      latest_by_root
        .entry(root.clone())
        .or_insert_with(|| {
          latest_offer_action_hash(root)
            .inspect_err(|err| warn!("Skipping offer {target} under a service type: {err:?}"))
            .ok()
        })
        .as_ref()
        .is_some_and(|latest| latest == target)
    })
    .map(|target| GetInput::new(target.into(), GetOptions::default()))
    .collect();
  let records = HDK
    .with(|hdk| hdk.borrow().get(get_input))?
    .into_iter()
    .flatten()
    .filter(|record| {
      let offer: Result<Offer, _> = record.clone().try_into();
      matches!(offer, Ok(offer) if offer.status == ListingStatus::Active)
    })
    .collect();
  Ok(records)
}
