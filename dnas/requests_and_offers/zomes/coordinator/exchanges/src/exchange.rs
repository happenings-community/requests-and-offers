use exchanges_integrity::*;
use hdk::prelude::*;
use utils::{
  errors::{AdministrationError, CommonError, ExchangeError},
  find_original_action_hash,
  grants::{can_i, require_grant, Ability},
  listing_authority::ListingOrganisation,
};

use crate::external_calls::{
  check_if_entity_is_accepted, get_agent_user, get_latest_medium_of_exchange_record, get_latest_offer_record,
  get_latest_request_record, get_user_active_offers, is_medium_of_exchange_approved, is_service_type_approved,
};

// ---------------------------------------------------------------------------
// Inputs
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Debug)]
pub struct CreateInterestInput {
  pub listing: ActionHash,
  pub listing_type: ListingType,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct CreateAgreementInput {
  pub listing: ActionHash,
  pub listing_type: ListingType,
  pub interest: ActionHash,
  pub primary: ExchangeTerm,
  pub reciprocal: ExchangeTerm,
  pub medium: String,
  /// Any revision of the medium: the agreement holds its root (#234).
  pub medium_hash: ActionHash,
  /// Under Service Exchange, the giver's offer the return is; any revision.
  #[serde(default)]
  pub reciprocal_offer: Option<ActionHash>,
  pub terms: String,
  pub delivery_timeframe: Timeframe,
}

/// A counter-proposal: the proposal it answers and the three things a counter
/// may change. Everything else is copied from the proposal (#332, #333).
#[derive(Serialize, Deserialize, Debug)]
pub struct CounterAgreementInput {
  pub agreement: ActionHash,
  pub primary_quantity: Option<Quantity>,
  pub reciprocal_quantity: Option<Quantity>,
  pub delivery_timeframe: Timeframe,
}

/// Recorded on the proposal a counter declines; the interface reads the chain
/// from `counters`, not from this wording.
pub const COUNTERED_NOTE: &str = "Countered with a new proposal";

#[derive(Serialize, Deserialize, Debug)]
pub struct RespondInput {
  pub agreement: ActionHash,
  pub accepted: bool,
  pub note: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ReviewInput {
  pub agreement: ActionHash,
  pub rating: u8,
  pub on_time: bool,
  pub as_agreed: bool,
  pub comment: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct CancelInput {
  pub agreement: ActionHash,
  pub note: String,
}

// ---------------------------------------------------------------------------
// Read model. Status is never stored; it is read from which entries exist.
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum ExchangeStatus {
  Proposed,
  Agreed,
  /// One party has marked their part done. Either may be first: the zome
  /// takes a completion from whoever is ready, and neither confirms the
  /// other's, so the status names the stage rather than the side.
  OneSideDone,
  Complete,
  Reviewed,
  Declined,
  Cancelled,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Exchange {
  pub agreement: Record,
  pub response: Option<Record>,
  pub provider_completion: Option<Record>,
  pub receiver_completion: Option<Record>,
  pub provider_review: Option<Record>,
  pub receiver_review: Option<Record>,
  pub cancellation: Option<Record>,
  pub status: ExchangeStatus,
  /// The counter-proposal that answers this one, if any: the next round of the
  /// same negotiation. The previous round is on the agreement itself, in
  /// `counters`.
  pub countered_by: Option<ActionHash>,
  /// An open proposal whose listing, or service return's offer, has changed since it
  /// was made: it can be declined, not accepted or countered. False once answered.
  pub revised: bool,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn my_pubkey() -> ExternResult<AgentPubKey> {
  Ok(agent_info()?.agent_initial_pubkey)
}

/// The calling agent's user hash, which must exist and be accepted.
fn my_accepted_user() -> ExternResult<ActionHash> {
  let me = my_pubkey()?;
  let links = get_agent_user(me)?;
  let user = links
    .first()
    .and_then(|l| l.target.clone().into_action_hash())
    .ok_or(CommonError::ActionHashNotFound("user".to_string()))?;
  if !check_if_entity_is_accepted("users".to_string(), user.clone())? {
    return Err(AdministrationError::EntityNotAccepted("user".to_string()).into());
  }
  Ok(user)
}

/// The user hash behind an agent, for the party who is not the caller.
fn user_for_agent(agent: AgentPubKey) -> ExternResult<ActionHash> {
  get_agent_user(agent)?
    .first()
    .and_then(|l| l.target.clone().into_action_hash())
    .ok_or(CommonError::ActionHashNotFound("user".to_string()).into())
}

/// Resolves a client-supplied hash to its Create. Propagating: every caller
/// here is about to write, and a link anchored on a fallback is permanent.
fn root(hash: ActionHash) -> ExternResult<ActionHash> {
  Ok(find_original_action_hash(hash)?.0)
}

fn links_from(base: ActionHash, link_type: LinkTypes) -> ExternResult<Vec<Link>> {
  let filter = link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  get_links(LinkQuery::new(base, filter), GetStrategy::Network)
}

fn records_from(base: ActionHash, link_type: LinkTypes) -> ExternResult<Vec<Record>> {
  let mut records = Vec::new();
  for link in links_from(base, link_type)? {
    if let Some(hash) = link.target.into_action_hash() {
      if let Some(record) = get(hash, GetOptions::default())? {
        records.push(record);
      }
    }
  }
  Ok(records)
}

fn entry_of<T: TryFrom<SerializedBytes, Error = SerializedBytesError>>(
  record: &Record,
  what: &str,
) -> ExternResult<T> {
  record
    .entry()
    .to_app_option::<T>()
    .map_err(CommonError::Serialize)?
    .ok_or(CommonError::EntryNotFound(what.to_string()).into())
}

/// Who may answer a proposal, by responding or countering: the member it was sent
/// to, or, when it was sent to an organisation's listing, anyone standing for that
/// listing (ruling 52), except the member whose interest it is about, who would be
/// answering their own proposal. The grant to carry, if standing for the listing.
fn answering_grant(agreement: &Agreement, me: &ActionHash) -> ExternResult<Option<ActionHash>> {
  if *me == agreement.counterparty {
    return Ok(None);
  }
  if &agreement.counterparty != listing_side_of(agreement) {
    return Err(AdministrationError::Unauthorized.into());
  }
  let interest = entry_of::<Interest>(&record_at(agreement.interest.clone(), "interest")?, "interest")?;
  if interest.user == *me {
    return Err(CommonError::InvalidData("You proposed this: someone else answers for the listing".to_string()).into());
  }
  Ok(Some(my_listing_grant(&agreement.listing)?.ok_or(AdministrationError::Unauthorized)?))
}

/// A removed listing takes no new interest and no new proposal (ruling 51), and nor
/// does one whose organisation is not accepted. Its
/// latest revision is read from the zome that holds it; validation sees only the
/// record a link or entry names, not which revision is latest, so this is the
/// coordinator's rule.
fn refuse_if_removed(listing: &ActionHash, kind: &ListingType) -> ExternResult<()> {
  let zome = match kind {
    ListingType::Offer => "offers",
    ListingType::Request => "requests",
  };
  if utils::listing_authority::listing_is_removed(zome, listing.clone())? {
    return Err(CommonError::InvalidData("This listing has been removed".to_string()).into());
  }
  // Nor does one whose organisation is suspended or closed: it has left the public
  // lists until the organisation is accepted again.
  if !utils::listing_authority::revision_shown_publicly(listing)? {
    return Err(utils::errors::OrganizationsError::ListingsPaused.into());
  }
  Ok(())
}

/// The revision of `original` its readers show as the latest, or `None` when that is
/// the original itself. What an agreement records, so validation reads that revision.
fn beyond_original(original: &ActionHash, latest: Option<Record>) -> Option<ActionHash> {
  latest.map(|record| record.action_address().clone()).filter(|hash| hash != original)
}

/// The listing's latest revision, as its readers show it, beyond the original.
fn listing_revision_now(listing: &ActionHash, listing_type: &ListingType) -> ExternResult<Option<ActionHash>> {
  let latest = match listing_type {
    ListingType::Offer => get_latest_offer_record(listing.clone())?,
    ListingType::Request => get_latest_request_record(listing.clone())?,
  };
  Ok(beyond_original(listing, latest))
}

/// An agreement is accepted only on the terms it was made against: the listing, and a
/// service return's offer, as they read then (Sam, 31 December). A revised one needs
/// both parties to agree again, so a new proposal. Declining is never refused.
fn refuse_if_terms_moved(agreement: &Agreement) -> ExternResult<()> {
  match terms_moved(agreement)? {
    Some(moved) => Err(moved.into()),
    None => Ok(()),
  }
}

/// Which of an agreement's terms has a newer revision than it names, if any.
fn terms_moved(agreement: &Agreement) -> ExternResult<Option<ExchangeError>> {
  if listing_revision_now(&agreement.listing, &agreement.listing_type)? != agreement.listing_revision {
    return Ok(Some(ExchangeError::ListingRevised));
  }
  if let Some(offer) = &agreement.reciprocal_offer {
    if beyond_original(offer, get_latest_offer_record(offer.clone())?) != agreement.reciprocal_offer_revision {
      return Ok(Some(ExchangeError::ReturnOfferRevised));
    }
  }
  Ok(None)
}

/// A proposal or counter is new business, which a retired catalogue item takes no more
/// of (Sam, 31 December): the listing's service type, and the medium it is settled in,
/// must still be approved. Open exchanges finish as they are.
fn refuse_if_retired(listing: &ActionHash, listing_type: &ListingType, medium: &ActionHash) -> ExternResult<()> {
  let latest = match listing_type {
    ListingType::Offer => get_latest_offer_record(listing.clone())?,
    ListingType::Request => get_latest_request_record(listing.clone())?,
  };
  let service_type = latest
    .and_then(|record| record.entry().to_app_option::<utils::listings::ListingServiceType>().ok().flatten())
    .and_then(|named| named.service_type_hash);
  if let Some(service_type) = service_type {
    if !is_service_type_approved(service_type)? {
      return Err(ExchangeError::ServiceTypeRetired.into());
    }
  }
  if !is_medium_of_exchange_approved(medium.clone())? {
    return Err(ExchangeError::MediumRetired.into());
  }
  Ok(())
}

/// As [`refuse_if_removed`], for a proposal's return offer when it names one: nothing is agreed on an
/// offer since removed, or one whose organisation is suspended or closed (Sam, 30
/// December). Asked on accepting and countering; proposing asks it of the giver's
/// offers directly.
fn refuse_if_return_gone(offer: &Option<ActionHash>) -> ExternResult<()> {
  match offer {
    Some(offer) => refuse_if_removed(offer, &ListingType::Offer),
    None => Ok(()),
  }
}

fn record_at(hash: ActionHash, what: &str) -> ExternResult<Record> {
  get(hash, GetOptions::default())?.ok_or(CommonError::RecordNotFound(what.to_string()).into())
}

fn agreement_at(hash: &ActionHash) -> ExternResult<(Record, Agreement)> {
  let record = record_at(hash.clone(), "agreement")?;
  let agreement = entry_of::<Agreement>(&record, "agreement")?;
  Ok((record, agreement))
}

/// The user an agreement names for its listing's side.
fn listing_side_of(agreement: &Agreement) -> &ActionHash {
  match agreement.listing_type {
    ListingType::Offer => &agreement.provider,
    ListingType::Request => &agreement.receiver,
  }
}

/// The caller's ManageListings grant for the organisation a listing names, if
/// the caller holds one: what lets them stand for an organisation's listing in
/// its exchanges (ruling 52). `None` for a personal listing.
fn my_listing_grant(listing: &ActionHash) -> ExternResult<Option<ActionHash>> {
  let record = must_get_valid_record(listing.clone())?;
  let named: Option<ListingOrganisation> = record.entry().to_app_option().ok().flatten();
  match named.and_then(|n| n.organization) {
    Some(org) => can_i(Ability::ManageListings, Some(org)),
    None => Ok(None),
  }
}

/// Which side the caller writes for, and the grant they carry to do it.
pub struct MySide {
  pub user: ActionHash,
  pub listing_side: bool,
  /// Set when the caller writes for the listing's side without being its named
  /// party: their ManageListings grant for the listing's organisation.
  pub listing_grant: Option<ActionHash>,
}

/// The caller's side of an agreement: a named party, or someone standing for an
/// organisation's listing in its named party's place (ruling 52).
fn my_side(agreement: &Agreement) -> ExternResult<MySide> {
  let me = my_accepted_user()?;
  let listing_user = listing_side_of(agreement).clone();
  if me == listing_user {
    return Ok(MySide { user: me, listing_side: true, listing_grant: None });
  }
  if me == agreement.provider || me == agreement.receiver {
    return Ok(MySide { user: me, listing_side: false, listing_grant: None });
  }
  match my_listing_grant(&agreement.listing)? {
    Some(grant) => Ok(MySide { user: me, listing_side: true, listing_grant: Some(grant) }),
    None => Err(AdministrationError::Unauthorized.into()),
  }
}

/// Of `records` (completions or reviews), the one written for a side. The
/// interest's side writes its own; anything else validation accepted was written
/// for the listing's side, by its named party or someone standing for it.
///
/// The earliest of a side's records, by timestamp and then action hash. Validation
/// cannot see a side's other entries, so a second completion or review on the same
/// side is written; every reader takes the same one.
fn for_side(records: &[Record], interest_agent: &AgentPubKey, listing_side: bool) -> Option<Record> {
  earliest(records.iter().filter(|r| (r.action().author() != interest_agent) == listing_side))
}

/// The earliest record, by timestamp and then action hash, so every reader agrees
/// whatever order links come back in.
fn earliest<'a>(records: impl Iterator<Item = &'a Record>) -> Option<Record> {
  records
    .min_by(|a, b| {
      (a.action().timestamp(), a.action_address()).cmp(&(b.action().timestamp(), b.action_address()))
    })
    .cloned()
}

/// The agent behind an agreement's interest side.
fn interest_agent_of(agreement: &Agreement) -> ExternResult<AgentPubKey> {
  let user = match agreement.listing_type {
    ListingType::Offer => &agreement.receiver,
    ListingType::Request => &agreement.provider,
  };
  Ok(record_at(user.clone(), "party")?.action().author().clone())
}

/// Completion and review presuppose an accepted agreement that has not been
/// cancelled; earlier or later they are refused rather than stored and ignored.
fn require_accepted(agreement_hash: &ActionHash) -> ExternResult<()> {
  if !records_from(agreement_hash.clone(), LinkTypes::AgreementCancellations)?.is_empty() {
    return Err(CommonError::InvalidData("this agreement was cancelled".to_string()).into());
  }
  let responses = records_from(agreement_hash.clone(), LinkTypes::AgreementResponses)?;
  let accepted = responses
    .first()
    .map(|r| entry_of::<Response>(r, "response"))
    .transpose()?
    .map(|r| r.accepted)
    .unwrap_or(false);
  if !accepted {
    return Err(CommonError::InvalidData("this agreement has not been accepted".to_string()).into());
  }
  Ok(())
}

/// The whole state derivation, with the records already read.
///
/// `response_accepted` is `None` when no Response entry exists, `Some(false)`
/// when one exists and declined, `Some(true)` when one exists and accepted.
/// Kept free of `Record` and of `ExternResult` so the invariant the design
/// note rests on can be tested without a conductor.
fn status_from(
  response_accepted: Option<bool>,
  cancelled: bool,
  provider_done: bool,
  receiver_done: bool,
  both_reviewed: bool,
) -> ExchangeStatus {
  if cancelled {
    return ExchangeStatus::Cancelled;
  }
  let accepted = match response_accepted {
    None => return ExchangeStatus::Proposed,
    Some(accepted) => accepted,
  };
  if !accepted {
    return ExchangeStatus::Declined;
  }
  if provider_done && receiver_done {
    return if both_reviewed { ExchangeStatus::Reviewed } else { ExchangeStatus::Complete };
  }
  if provider_done || receiver_done {
    return ExchangeStatus::OneSideDone;
  }
  ExchangeStatus::Agreed
}

fn derive_status(
  response: Option<&Record>,
  cancellation: Option<&Record>,
  provider_done: bool,
  receiver_done: bool,
  both_reviewed: bool,
) -> ExternResult<ExchangeStatus> {
  // A cancelled exchange short-circuits before the Response is decoded, as it
  // did before this was split: a cancellation is readable even if nothing else is.
  if cancellation.is_some() {
    return Ok(ExchangeStatus::Cancelled);
  }
  let response_accepted = response
    .map(|r| entry_of::<Response>(r, "response"))
    .transpose()?
    .map(|r| r.accepted);
  Ok(status_from(
    response_accepted,
    false,
    provider_done,
    receiver_done,
    both_reviewed,
  ))
}

fn assemble(agreement_record: Record) -> ExternResult<Exchange> {
  let hash = agreement_record.signed_action.hashed.hash.clone();
  let agreement = entry_of::<Agreement>(&agreement_record, "agreement")?;
  let responses = records_from(hash.clone(), LinkTypes::AgreementResponses)?;
  let completions = records_from(hash.clone(), LinkTypes::AgreementCompletions)?;
  let reviews = records_from(hash.clone(), LinkTypes::AgreementReviews)?;
  let cancellations = records_from(hash.clone(), LinkTypes::AgreementCancellations)?;
  let countered_by = links_from(hash, LinkTypes::AgreementCounters)?
    .into_iter()
    .find_map(|link| link.target.into_action_hash());
  let response = earliest(responses.iter());
  let cancellation = earliest(cancellations.iter());
  // Completions and reviews are authored by agents; the parties are user
  // hashes. Split them by the agents behind the party records so readers
  // see roles, not keys.
  let provider_agent = record_at(agreement.provider.clone(), "provider")?
    .action()
    .author()
    .clone();
  let receiver_agent = record_at(agreement.receiver.clone(), "receiver")?
    .action()
    .author()
    .clone();
  // The listing's side may be written for by someone standing in for its named
  // party (ruling 52), so entries are sorted by side: the interest's side by its
  // own agent, the listing's side by everything else.
  let (interest_agent, provider_is_listing) = match agreement.listing_type {
    ListingType::Offer => (receiver_agent.clone(), true),
    ListingType::Request => (provider_agent.clone(), false),
  };
  let provider_completion = for_side(&completions, &interest_agent, provider_is_listing);
  let receiver_completion = for_side(&completions, &interest_agent, !provider_is_listing);
  let provider_review = for_side(&reviews, &interest_agent, provider_is_listing);
  let receiver_review = for_side(&reviews, &interest_agent, !provider_is_listing);
  let status = derive_status(
    response.as_ref(),
    cancellation.as_ref(),
    provider_completion.is_some(),
    receiver_completion.is_some(),
    provider_review.is_some() && receiver_review.is_some(),
  )?;
  let revised = matches!(status, ExchangeStatus::Proposed) && terms_moved(&agreement)?.is_some();
  Ok(Exchange {
    agreement: agreement_record,
    response,
    provider_completion,
    receiver_completion,
    provider_review,
    receiver_review,
    cancellation,
    status,
    countered_by,
    revised,
  })
}

// ---------------------------------------------------------------------------
// Interest
// ---------------------------------------------------------------------------

#[hdk_extern]
pub fn create_interest(input: CreateInterestInput) -> ExternResult<Record> {
  let me = my_accepted_user()?;
  let listing = root(input.listing)?;
  refuse_if_removed(&listing, &input.listing_type)?;
  let listing_record = must_get_valid_record(listing.clone())?;
  if listing_record.action().author() == &my_pubkey()? {
    return Err(CommonError::InvalidData("a member cannot register interest in their own listing".to_string()).into());
  }
  // Validation refuses a second live interest too (#354); asking our own chain
  // first gives the member a plain answer instead of a validation failure.
  if have_live_interest(&listing)? {
    return Err(CommonError::InvalidData("you have already shown interest in this listing".to_string()).into());
  }
  let grant = require_grant(Ability::Participate, None)?;
  let hash = create_entry(&EntryTypes::Interest(Interest {
    listing: listing.clone(),
    listing_type: input.listing_type,
    user: me.clone(),
    grant: Some(grant),
  }))?;
  create_link(listing, hash.clone(), LinkTypes::ListingInterests, ())?;
  create_link(me, hash.clone(), LinkTypes::UserInterests, ())?;
  record_at(hash, "interest")
}

/// Whether my own chain holds an interest in `listing` that I have not withdrawn.
fn have_live_interest(listing: &ActionHash) -> ExternResult<bool> {
  let interests = query(
    ChainQueryFilter::new()
      .entry_type(UnitEntryTypes::Interest.try_into()?)
      .include_entries(true),
  )?;
  let withdrawn: Vec<ActionHash> = query(ChainQueryFilter::new().action_type(ActionType::Delete))?
    .iter()
    .filter_map(|record| match &record.action().data {
      ActionData::Delete(delete) => Some(delete.deletes_address.clone()),
      _ => None,
    })
    .collect();
  for record in interests {
    if withdrawn.contains(record.action_address()) {
      continue;
    }
    if let Ok(Some(interest)) = record.entry().to_app_option::<Interest>() {
      if interest.listing == *listing {
        return Ok(true);
      }
    }
  }
  Ok(false)
}

#[hdk_extern]
pub fn withdraw_interest(interest: ActionHash) -> ExternResult<ActionHash> {
  let interest = root(interest)?;
  delete_entry(interest)
}

#[hdk_extern]
pub fn get_interests_for_listing(listing: ActionHash) -> ExternResult<Vec<Record>> {
  records_from(root(listing)?, LinkTypes::ListingInterests)
}

#[hdk_extern]
pub fn get_my_interests(_: ()) -> ExternResult<Vec<Record>> {
  let me = my_accepted_user()?;
  records_from(me, LinkTypes::UserInterests)
}

// ---------------------------------------------------------------------------
// Agreement
// ---------------------------------------------------------------------------

/// Either party writes the agreement up. The caller supplies the listing, the
/// interest and the terms; provider, receiver and counterparty are derived
/// here from the listing's author and the listing type, and derived again in
/// validation, so a client cannot misname the parties.
#[hdk_extern]
pub fn create_agreement(input: CreateAgreementInput) -> ExternResult<Record> {
  let me = my_pubkey()?;
  let my_user = my_accepted_user()?;
  let listing = root(input.listing)?;
  let interest = root(input.interest)?;

  let listing_author = must_get_valid_record(listing.clone())?.action().author().clone();
  let interest_record = must_get_valid_record(interest.clone())?;
  let interest_entry = entry_of::<Interest>(&interest_record, "interest")?;
  if interest_entry.listing != listing {
    return Err(CommonError::InvalidData("interest is for a different listing".to_string()).into());
  }
  refuse_if_removed(&listing, &interest_entry.listing_type)?;
  let interest_author = interest_record.action().author().clone();

  // The caller writes for the interest's side, or for the listing's: as its
  // poster, or, on an organisation's listing, holding ManageListings there
  // (ruling 52). The interest's side names the poster as the listing's party.
  let (other_agent, listing_grant) = if me == interest_author {
    (listing_author.clone(), None)
  } else if me == listing_author {
    (interest_author.clone(), None)
  } else if let Some(grant) = my_listing_grant(&listing)? {
    (interest_author.clone(), Some(grant))
  } else {
    return Err(AdministrationError::Unauthorized.into());
  };
  let other_user = user_for_agent(other_agent)?;

  let (listing_author_user, interested_user) = if me == interest_author {
    (other_user.clone(), my_user.clone())
  } else {
    (my_user.clone(), other_user.clone())
  };
  let (provider, receiver) = match input.listing_type {
    ListingType::Offer => (listing_author_user, interested_user),
    ListingType::Request => (interested_user, listing_author_user),
  };

  let medium_hash = root(input.medium_hash)?;
  refuse_if_retired(&listing, &input.listing_type, &medium_hash)?;
  // The label names the revision whose name it shows: the latest, as the page reads
  // it. A label that is not the latest name was read before a rename.
  let latest_medium = get_latest_medium_of_exchange_record(medium_hash.clone())?;
  let latest_name = latest_medium
    .as_ref()
    .and_then(|record| record.entry().to_app_option::<utils::listings::MediumName>().ok().flatten())
    .map(|medium| medium.name);
  if latest_name.as_deref() != Some(input.medium.as_str()) {
    return Err(ExchangeError::MediumRenamed.into());
  }
  let medium_revision = beyond_original(&medium_hash, latest_medium);
  let listing_revision = listing_revision_now(&listing, &input.listing_type)?;
  // Validation reads the offer itself but not whether it is still active, which is a
  // status on its latest revision: that is checked here, once, at writing.
  let (reciprocal_offer, reciprocal_offer_revision) = match input.reciprocal_offer {
    None => (None, None),
    Some(offer) => {
      let offer = root(offer)?;
      let mut latest = None;
      for record in get_user_active_offers(receiver.clone())? {
        if root(record.action_address().clone())? == offer {
          latest = Some(record);
        }
      }
      let Some(latest) = latest else {
        return Err(CommonError::InvalidData("the return's offer is not one of the giver's active offers".to_string()).into());
      };
      let title = latest.entry().to_app_option::<utils::listings::OfferTitle>().ok().flatten().map(|offer| offer.title);
      if title.as_deref() != Some(input.reciprocal.resource_conforms_to.as_str()) {
        return Err(ExchangeError::ReturnOfferChanged.into());
      }
      // The giver's own list shows them everything, a paused organisation's offers
      // included, so whether the return's offer is shown publicly is asked here.
      if !utils::listing_authority::revision_shown_publicly(&offer)? {
        return Err(utils::errors::OrganizationsError::ListingsPaused.into());
      }
      let revision = beyond_original(&offer, Some(latest));
      (Some(offer), revision)
    }
  };
  let grant = require_grant(Ability::Participate, None)?;
  let hash = create_entry(&EntryTypes::Agreement(Agreement {
    listing: listing.clone(),
    listing_type: input.listing_type,
    interest,
    counterparty: other_user.clone(),
    provider,
    receiver,
    primary: input.primary,
    reciprocal: input.reciprocal,
    medium: input.medium,
    medium_hash,
    reciprocal_offer,
    medium_revision,
    reciprocal_offer_revision,
    listing_revision,
    terms: input.terms,
    delivery_timeframe: input.delivery_timeframe,
    counters: None,
    grant: Some(grant),
    listing_grant,
  }))?;
  create_link(listing, hash.clone(), LinkTypes::ListingAgreements, ())?;
  create_link(my_user, hash.clone(), LinkTypes::UserAgreements, ())?;
  create_link(other_user, hash.clone(), LinkTypes::UserAgreements, ())?;
  record_at(hash, "agreement")
}

/// Declines a proposal and answers it with a counter-proposal, in one commit,
/// so neither can exist without the other (#333).
///
/// Only the member the proposal was sent to may counter it, and only while it
/// is unanswered and not cancelled. The counter copies the proposal and changes
/// only what the input carries; validation refuses anything else.
#[hdk_extern]
pub fn counter_agreement(input: CounterAgreementInput) -> ExternResult<Record> {
  let countered_hash = root(input.agreement)?;
  let (_, countered) = agreement_at(&countered_hash)?;
  let me = my_accepted_user()?;
  let listing_grant = answering_grant(&countered, &me)?;
  // A counter is a new proposal, which a removed listing does not take (ruling 51).
  refuse_if_removed(&countered.listing, &countered.listing_type)?;
  refuse_if_return_gone(&countered.reciprocal_offer)?;
  // A counter keeps the proposal's terms, so it cannot go ahead on terms that moved.
  refuse_if_terms_moved(&countered)?;
  refuse_if_retired(&countered.listing, &countered.listing_type, &countered.medium_hash)?;
  if !links_from(countered_hash.clone(), LinkTypes::AgreementResponses)?.is_empty() {
    return Err(CommonError::InvalidData("this proposal already has a response".to_string()).into());
  }
  if !links_from(countered_hash.clone(), LinkTypes::AgreementCancellations)?.is_empty() {
    return Err(CommonError::InvalidData("this proposal was withdrawn".to_string()).into());
  }

  // Read before the decline: the counter must follow the decline on the chain
  // with nothing between them, and a grant lookup is a read, not a write.
  let grant = require_grant(Ability::Participate, None)?;

  let decline = create_entry(&EntryTypes::Response(Response {
    agreement: countered_hash.clone(),
    accepted: false,
    note: COUNTERED_NOTE.to_string(),
    listing_grant: listing_grant.clone(),
  }))?;

  // The counter is the very next action after the decline: validation requires
  // it, so one decline can only ever back one counter. Links come after both.
  // The proposal's author becomes the one this counter is sent to.
  let other_user = countered_writer(&countered, &countered.counterparty);
  let hash = create_entry(&EntryTypes::Agreement(Agreement {
    listing: countered.listing.clone(),
    listing_type: countered.listing_type.clone(),
    interest: countered.interest.clone(),
    counterparty: other_user.clone(),
    provider: countered.provider.clone(),
    receiver: countered.receiver.clone(),
    primary: ExchangeTerm {
      quantity: input.primary_quantity,
      ..countered.primary.clone()
    },
    reciprocal: ExchangeTerm {
      quantity: input.reciprocal_quantity,
      ..countered.reciprocal.clone()
    },
    medium: countered.medium.clone(),
    medium_hash: countered.medium_hash.clone(),
    reciprocal_offer: countered.reciprocal_offer.clone(),
    medium_revision: countered.medium_revision.clone(),
    reciprocal_offer_revision: countered.reciprocal_offer_revision.clone(),
    listing_revision: countered.listing_revision.clone(),
    terms: countered.terms.clone(),
    delivery_timeframe: input.delivery_timeframe,
    grant: Some(grant),
    listing_grant,
    counters: Some(Countering {
      agreement: countered_hash.clone(),
      decline: decline.clone(),
    }),
  }))?;
  create_link(countered_hash.clone(), decline, LinkTypes::AgreementResponses, ())?;
  create_link(countered.listing, hash.clone(), LinkTypes::ListingAgreements, ())?;
  create_link(me, hash.clone(), LinkTypes::UserAgreements, ())?;
  create_link(other_user, hash.clone(), LinkTypes::UserAgreements, ())?;
  create_link(countered_hash, hash.clone(), LinkTypes::AgreementCounters, ())?;
  record_at(hash, "agreement")
}

/// The party who wrote an agreement: of provider and receiver, the one that is
/// not its counterparty.
fn countered_writer(agreement: &Agreement, counterparty: &ActionHash) -> ActionHash {
  if &agreement.provider == counterparty {
    agreement.receiver.clone()
  } else {
    agreement.provider.clone()
  }
}

#[hdk_extern]
pub fn respond_to_agreement(input: RespondInput) -> ExternResult<Record> {
  let agreement_hash = root(input.agreement)?;
  let (_, agreement) = agreement_at(&agreement_hash)?;
  let me = my_accepted_user()?;
  let listing_grant = answering_grant(&agreement, &me)?;
  if !links_from(agreement_hash.clone(), LinkTypes::AgreementResponses)?.is_empty() {
    return Err(CommonError::InvalidData("this agreement already has a response".to_string()).into());
  }
  if !links_from(agreement_hash.clone(), LinkTypes::AgreementCancellations)?.is_empty() {
    return Err(CommonError::InvalidData("this proposal was withdrawn".to_string()).into());
  }
  // Nothing new is agreed on a removed listing (Sam, 30 December): an open proposal
  // can still be declined, which closes it, but not accepted.
  if input.accepted {
    refuse_if_removed(&agreement.listing, &agreement.listing_type)?;
    refuse_if_return_gone(&agreement.reciprocal_offer)?;
    refuse_if_terms_moved(&agreement)?;
  }
  let hash = create_entry(&EntryTypes::Response(Response {
    agreement: agreement_hash.clone(),
    accepted: input.accepted,
    note: input.note,
    listing_grant,
  }))?;
  create_link(agreement_hash, hash.clone(), LinkTypes::AgreementResponses, ())?;
  record_at(hash, "response")
}

#[hdk_extern]
pub fn complete_agreement(agreement: ActionHash) -> ExternResult<Record> {
  let agreement_hash = root(agreement)?;
  let (_, agreement) = agreement_at(&agreement_hash)?;
  let side = my_side(&agreement)?;
  require_accepted(&agreement_hash)?;
  let existing = records_from(agreement_hash.clone(), LinkTypes::AgreementCompletions)?;
  if for_side(&existing, &interest_agent_of(&agreement)?, side.listing_side).is_some() {
    return Err(CommonError::InvalidData("your side has already marked this exchange done".to_string()).into());
  }
  let hash = create_entry(&EntryTypes::Completion(Completion {
    agreement: agreement_hash.clone(),
    listing_grant: side.listing_grant,
  }))?;
  create_link(agreement_hash, hash.clone(), LinkTypes::AgreementCompletions, ())?;
  record_at(hash, "completion")
}

#[hdk_extern]
pub fn review_agreement(input: ReviewInput) -> ExternResult<Record> {
  let agreement_hash = root(input.agreement)?;
  let (_, agreement) = agreement_at(&agreement_hash)?;
  let side = my_side(&agreement)?;
  require_accepted(&agreement_hash)?;
  let existing = records_from(agreement_hash.clone(), LinkTypes::AgreementReviews)?;
  if for_side(&existing, &interest_agent_of(&agreement)?, side.listing_side).is_some() {
    return Err(CommonError::InvalidData("your side has already reviewed this exchange".to_string()).into());
  }
  let hash = create_entry(&EntryTypes::Review(Review {
    agreement: agreement_hash.clone(),
    rating: input.rating,
    on_time: input.on_time,
    as_agreed: input.as_agreed,
    comment: input.comment,
    listing_grant: side.listing_grant,
  }))?;
  create_link(agreement_hash, hash.clone(), LinkTypes::AgreementReviews, ())?;
  record_at(hash, "review")
}

#[hdk_extern]
pub fn cancel_agreement(input: CancelInput) -> ExternResult<Record> {
  let agreement_hash = root(input.agreement)?;
  let (_, agreement) = agreement_at(&agreement_hash)?;
  let side = my_side(&agreement)?;
  let hash = create_entry(&EntryTypes::Cancellation(Cancellation {
    agreement: agreement_hash.clone(),
    note: input.note,
    listing_grant: side.listing_grant,
  }))?;
  create_link(agreement_hash, hash.clone(), LinkTypes::AgreementCancellations, ())?;
  record_at(hash, "cancellation")
}

// ---------------------------------------------------------------------------
// Reads
// ---------------------------------------------------------------------------

#[hdk_extern]
pub fn get_exchange(agreement: ActionHash) -> ExternResult<Exchange> {
  let hash = root(agreement)?;
  let record = record_at(hash, "agreement")?;
  assemble(record)
}

#[hdk_extern]
pub fn get_my_exchanges(_: ()) -> ExternResult<Vec<Exchange>> {
  let me = my_accepted_user()?;
  records_from(me, LinkTypes::UserAgreements)?
    .into_iter()
    .map(assemble)
    .collect()
}

#[hdk_extern]
pub fn get_exchanges_for_listing(listing: ActionHash) -> ExternResult<Vec<Exchange>> {
  records_from(root(listing)?, LinkTypes::ListingAgreements)?
    .into_iter()
    .map(assemble)
    .collect()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
  use super::*;

  /// Reads as the state diagram does: which entries exist, in the order a
  /// reader meets them.
  fn status(
    response_accepted: Option<bool>,
    cancelled: bool,
    provider_done: bool,
    receiver_done: bool,
    both_reviewed: bool,
  ) -> ExchangeStatus {
    status_from(response_accepted, cancelled, provider_done, receiver_done, both_reviewed)
  }

  #[test]
  fn no_response_yet_is_proposed() {
    assert_eq!(status(None, false, false, false, false), ExchangeStatus::Proposed);
  }

  #[test]
  fn a_declined_response_is_declined() {
    assert_eq!(status(Some(false), false, false, false, false), ExchangeStatus::Declined);
  }

  #[test]
  fn an_accepted_response_with_nothing_done_is_agreed() {
    assert_eq!(status(Some(true), false, false, false, false), ExchangeStatus::Agreed);
  }

  /// Either party may mark their part done first, and the exchange has moved
  /// on when one has: neither side is the payment for the other, and neither
  /// confirms the other's.
  #[test]
  fn the_receiver_completing_first_is_one_side_done() {
    assert_eq!(status(Some(true), false, false, true, false), ExchangeStatus::OneSideDone);
  }

  #[test]
  fn the_provider_completing_first_is_one_side_done() {
    assert_eq!(status(Some(true), false, true, false, false), ExchangeStatus::OneSideDone);
  }

  #[test]
  fn both_completions_without_both_reviews_is_complete() {
    assert_eq!(status(Some(true), false, true, true, false), ExchangeStatus::Complete);
  }

  #[test]
  fn both_completions_and_both_reviews_is_reviewed() {
    assert_eq!(status(Some(true), false, true, true, true), ExchangeStatus::Reviewed);
  }

  /// Withdrawn and cancelled are the same Cancellation entry; the record does
  /// not tell them apart, the reader does, by whether a Response exists.
  #[test]
  fn a_cancellation_before_any_response_is_cancelled() {
    assert_eq!(status(None, true, false, false, false), ExchangeStatus::Cancelled);
  }

  #[test]
  fn a_cancellation_after_acceptance_is_cancelled() {
    assert_eq!(status(Some(true), true, false, false, false), ExchangeStatus::Cancelled);
  }

  /// Cancellation outranks everything, including a fully completed and
  /// reviewed exchange. Append-only means a late Cancellation is still read.
  #[test]
  fn cancellation_outranks_every_other_entry() {
    assert_eq!(status(Some(true), true, true, true, true), ExchangeStatus::Cancelled);
    assert_eq!(status(Some(false), true, true, true, true), ExchangeStatus::Cancelled);
  }

  /// Reviews cannot move the status on their own: without both completions,
  /// `both_reviewed` changes nothing.
  #[test]
  fn reviews_alone_never_move_the_status() {
    assert_eq!(status(Some(true), false, false, false, true), ExchangeStatus::Agreed);
    assert_eq!(status(Some(true), false, false, true, true), ExchangeStatus::OneSideDone);
    assert_eq!(status(Some(true), false, true, false, true), ExchangeStatus::OneSideDone);
  }

  /// Totality, pinned against written-out expectations rather than against a
  /// second copy of the logic. A mirror of the implementation would agree with
  /// any change to it, including a wrong one.
  #[test]
  fn a_cancellation_pins_all_twenty_four_cancelled_combinations() {
    for provider_done in [false, true] {
      for receiver_done in [false, true] {
        for both_reviewed in [false, true] {
          for response_accepted in [None, Some(false), Some(true)] {
            assert_eq!(
              status(response_accepted, true, provider_done, receiver_done, both_reviewed),
              ExchangeStatus::Cancelled,
              "response_accepted={response_accepted:?} provider_done={provider_done} receiver_done={receiver_done} both_reviewed={both_reviewed}"
            );
          }
        }
      }
    }
  }

  #[test]
  fn without_a_response_nothing_else_moves_the_status() {
    for provider_done in [false, true] {
      for receiver_done in [false, true] {
        for both_reviewed in [false, true] {
          assert_eq!(
            status(None, false, provider_done, receiver_done, both_reviewed),
            ExchangeStatus::Proposed,
            "provider_done={provider_done} receiver_done={receiver_done} both_reviewed={both_reviewed}"
          );
          assert_eq!(
            status(Some(false), false, provider_done, receiver_done, both_reviewed),
            ExchangeStatus::Declined,
            "provider_done={provider_done} receiver_done={receiver_done} both_reviewed={both_reviewed}"
          );
        }
      }
    }
  }

  /// The eight live combinations once an Agreement is accepted, each expected
  /// value written out. This is the table the design note describes.
  #[test]
  fn the_accepted_table_is_written_out() {
    // (provider_done, receiver_done, both_reviewed) -> status
    let table = [
      ((false, false, false), ExchangeStatus::Agreed),
      ((false, false, true), ExchangeStatus::Agreed),
      ((false, true, false), ExchangeStatus::OneSideDone),
      ((false, true, true), ExchangeStatus::OneSideDone),
      ((true, false, false), ExchangeStatus::OneSideDone),
      ((true, false, true), ExchangeStatus::OneSideDone),
      ((true, true, false), ExchangeStatus::Complete),
      ((true, true, true), ExchangeStatus::Reviewed),
    ];
    for ((provider_done, receiver_done, both_reviewed), want) in table {
      assert_eq!(
        status(Some(true), false, provider_done, receiver_done, both_reviewed),
        want,
        "provider_done={provider_done} receiver_done={receiver_done} both_reviewed={both_reviewed}"
      );
    }
  }
}
