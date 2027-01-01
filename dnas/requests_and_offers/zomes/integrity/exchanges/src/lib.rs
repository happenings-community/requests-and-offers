use hdi::prelude::*;
use utils::errors::{invalid, CommonError, ExchangeValidationError};
use utils::grants::{check_act, Ability};
use utils::listing_rules::timeframe_problem;
use utils::listings::{ListingMediums, MediumKind, MediumName, OfferTitle};
use utils::links::{writes, MEDIUM_OF_EXCHANGE, OFFER};
use utils::listing_authority::ListingOrganisation;
pub use utils::{Timeframe, TimeframePreset};

/// Which kind of listing an exchange settles. Carried on entries so the
/// coordinator looks the listing up in the right zome and a cross-zome error
/// propagates rather than reading as absence.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum ListingType {
  Request,
  Offer,
}

/// Whose hands a resource moves out of, relative to the party the term
/// belongs to.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Direction {
  Provide,
  Receive,
}

/// What the reciprocal side is, as framed by the medium of exchange. The
/// primary side is always a service.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum ResourceKind {
  Service,
  Currency,
  Gift,
  Tbd,
}

// Exact decimals live in `utils::decimal`, shared with listings since #380; they are
// re-exported here so `exchanges_integrity::Quantity` and the rest keep working.
pub use utils::decimal::{
  decimal_problem, is_positive, same_amount, Quantity, MAX_FRACTION_DIGITS, MAX_INTEGER_DIGITS,
};

/// One side of the pair. Mirrors an hREA intent: a transfer, in a direction,
/// of a resource conforming to a specification, optionally quantified.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ExchangeTerm {
  pub direction: Direction,
  pub resource_conforms_to: String,
  pub resource_kind: ResourceKind,
  pub quantity: Option<Quantity>,
}

/// A member marking a listing as one they want to talk about. The first
/// entry of every exchange; an agreement must point at one.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Interest {
  pub listing: ActionHash,
  pub listing_type: ListingType,
  /// The interested member's user hash, so a listing's author sees who.
  pub user: ActionHash,
  /// The grant this write rests on: member held by the author.
  #[serde(default)]
  pub grant: Option<ActionHash>,
}

/// Which proposal a counter-proposal answers, and the decline that closed it.
///
/// Both hashes are carried so validation can check the pair from the records
/// themselves: it reads only what an entry names, never links, so the decline
/// has to be named to be checked.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Countering {
  /// The agreement being countered.
  pub agreement: ActionHash,
  /// The countering member's decline of that agreement.
  pub decline: ActionHash,
}

/// What two parties agreed off-app, written up by either of them. The
/// listing, the interest it settles, the two parties as user hashes, and the
/// terms. The medium is the frame the reciprocal term is read through and is
/// never itself a term.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Agreement {
  pub listing: ActionHash,
  pub listing_type: ListingType,
  pub interest: ActionHash,
  pub counterparty: ActionHash,
  pub provider: ActionHash,
  pub receiver: ActionHash,
  pub primary: ExchangeTerm,
  pub reciprocal: ExchangeTerm,
  /// The medium's name as it read when the agreement was written: display text.
  /// What the rules check is `medium_hash`.
  pub medium: String,
  /// The medium of exchange, by its original (root) hash, which the listing must
  /// name (#234). The return's kind is checked against its code and type.
  pub medium_hash: ActionHash,
  /// Under Service Exchange, the offer the return is: written by the member who gives
  /// the return, and named by title in the reciprocal term. `None` for any other return.
  #[serde(default)]
  pub reciprocal_offer: Option<ActionHash>,
  /// The revision of the medium whose name `medium` shows; `None` for the original.
  /// Validation checks it is a revision of `medium_hash` and that the names match.
  #[serde(default)]
  pub medium_revision: Option<ActionHash>,
  /// Under Service Exchange, the revision of `reciprocal_offer` whose title the
  /// return names; `None` for the original.
  #[serde(default)]
  pub reciprocal_offer_revision: Option<ActionHash>,
  /// The revision of the listing this agreement was made against; `None` for the
  /// original. A listing changed since then has changed the terms, so the app refuses
  /// to accept the agreement until both parties agree again.
  #[serde(default)]
  pub listing_revision: Option<ActionHash>,
  pub terms: String,
  /// When the exchange is due: a preset or a window of dates (#380), typed so the
  /// counter rule compares values and the hREA mirror can set a due date.
  pub delivery_timeframe: Timeframe,
  /// Set on a counter-proposal: the proposal it answers and the decline that
  /// closed it. `None` on a first proposal. Rounds of one negotiation form a
  /// chain through this field (#333).
  pub counters: Option<Countering>,
  /// The grant this write rests on: member held by the author.
  #[serde(default)]
  pub grant: Option<ActionHash>,
  /// On an organisation's listing, the grant of whoever stands for the listing's
  /// side without being its poster: their ManageListings grant for the
  /// organisation (stewarding step 3, ruling 52). On a first agreement it is the
  /// named listing-side party's; on every later entry, the author's when they
  /// write for that side in someone else's place. `None` otherwise.
  #[serde(default)]
  pub listing_grant: Option<ActionHash>,
}

/// The other party accepting or declining an agreement.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Response {
  pub agreement: ActionHash,
  pub accepted: bool,
  pub note: String,
  /// On an organisation's listing, the grant of whoever stands for the listing's
  /// side without being its poster: their ManageListings grant for the
  /// organisation (stewarding step 3, ruling 52). On a first agreement it is the
  /// named listing-side party's; on every later entry, the author's when they
  /// write for that side in someone else's place. `None` otherwise.
  #[serde(default)]
  pub listing_grant: Option<ActionHash>,
}

/// One party recording that their part is done.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Completion {
  pub agreement: ActionHash,
  /// On an organisation's listing, the grant of whoever stands for the listing's
  /// side without being its poster: their ManageListings grant for the
  /// organisation (stewarding step 3, ruling 52). On a first agreement it is the
  /// named listing-side party's; on every later entry, the author's when they
  /// write for that side in someone else's place. `None` otherwise.
  #[serde(default)]
  pub listing_grant: Option<ActionHash>,
}

/// One party's review of an exchange.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Review {
  pub agreement: ActionHash,
  pub rating: u8,
  pub on_time: bool,
  pub as_agreed: bool,
  pub comment: String,
  /// On an organisation's listing, the grant of whoever stands for the listing's
  /// side without being its poster: their ManageListings grant for the
  /// organisation (stewarding step 3, ruling 52). On a first agreement it is the
  /// named listing-side party's; on every later entry, the author's when they
  /// write for that side in someone else's place. `None` otherwise.
  #[serde(default)]
  pub listing_grant: Option<ActionHash>,
}

/// Either party withdrawing from an agreement.
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Cancellation {
  pub agreement: ActionHash,
  pub note: String,
  /// On an organisation's listing, the grant of whoever stands for the listing's
  /// side without being its poster: their ManageListings grant for the
  /// organisation (stewarding step 3, ruling 52). On a first agreement it is the
  /// named listing-side party's; on every later entry, the author's when they
  /// write for that side in someone else's place. `None` otherwise.
  #[serde(default)]
  pub listing_grant: Option<ActionHash>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type")]
#[hdk_entry_types]
#[unit_enum(UnitEntryTypes)]
pub enum EntryTypes {
  Interest(Interest),
  Agreement(Agreement),
  Response(Response),
  Completion(Completion),
  Review(Review),
  Cancellation(Cancellation),
}

#[derive(Serialize, Deserialize)]
#[hdk_link_types]
pub enum LinkTypes {
  /// Listing Create -> Interest.
  ListingInterests,
  /// User Create -> Interest, for the member's own dashboard.
  UserInterests,
  /// Listing Create -> Agreement.
  ListingAgreements,
  /// User Create -> Agreement, written for both parties.
  UserAgreements,
  /// Agreement Create -> Response.
  AgreementResponses,
  /// Agreement Create -> Completion.
  AgreementCompletions,
  /// Agreement Create -> Review.
  AgreementReviews,
  /// Agreement Create -> Cancellation.
  AgreementCancellations,
  /// Agreement Create -> the counter-proposal that answers it, so a chain of
  /// rounds can be read forwards as well as back.
  AgreementCounters,
}

#[hdk_extern]
pub fn genesis_self_check(_data: GenesisSelfCheckData) -> ExternResult<ValidateCallbackResult> {
  Ok(ValidateCallbackResult::Valid)
}

// ---------------------------------------------------------------------------
// Deterministic reads. Validation may use must_get_* and nothing else, so
// every rule below reads exactly the records the entry names and no links.
// ---------------------------------------------------------------------------

/// The record at a hash, which must be a Create: the chain-root rule at the
/// validation layer. A revision handed in as an identity is refused here on
/// every peer, which is what makes any coordinator fallback safe.
fn create_record(hash: &ActionHash, what: &str) -> ExternResult<Result<Record, ExchangeValidationError>> {
  let record = must_get_valid_record(hash.clone())?;
  match &record.action().data {
    ActionData::Create(_) => Ok(Ok(record)),
    _ => Ok(Err(ExchangeValidationError::NotACreate(what.to_string()))),
  }
}

fn author_of(record: &Record) -> AgentPubKey {
  record.action().author().clone()
}

fn entry_of<T: TryFrom<SerializedBytes, Error = SerializedBytesError>>(
  record: &Record,
  what: &str,
) -> ExternResult<Result<T, ExchangeValidationError>> {
  match record.entry().to_app_option::<T>() {
    Ok(Some(entry)) => Ok(Ok(entry)),
    Ok(None) => Ok(Err(ExchangeValidationError::NoEntry(what.to_string()))),
    Err(e) => Err(CommonError::Serialize(e).into()),
  }
}

/// Reads an agreement by hash, checking it is a Create. Returns the record
/// and the deserialized entry, or the reason it is unusable.
fn agreement_at(hash: &ActionHash) -> ExternResult<Result<(Record, Agreement), ExchangeValidationError>> {
  let record = match create_record(hash, "agreement")? {
    Ok(r) => r,
    Err(reason) => return Ok(Err(reason)),
  };
  let agreement = match entry_of::<Agreement>(&record, "agreement")? {
    Ok(a) => a,
    Err(reason) => return Ok(Err(reason)),
  };
  Ok(Ok((record, agreement)))
}

/// The agent behind a user hash: the author of the user's Create.
fn agent_for_user(user: &ActionHash) -> ExternResult<Result<AgentPubKey, ExchangeValidationError>> {
  Ok(create_record(user, "user")?.map(|r| author_of(&r)))
}

/// The organisation a listing names, if any, read from its original record.
fn listing_organisation(listing: &Record) -> Option<ActionHash> {
  let named: Option<ListingOrganisation> = listing.entry().to_app_option().ok().flatten();
  named.and_then(|n| n.organization)
}

/// Whether `agent` may stand for a listing's side of an exchange: its poster, or,
/// on an organisation's listing, a holder of ManageListings for that organisation,
/// shown by `grant` (stewarding step 3, ruling 52). The listing is the
/// organisation's, so its people carry on when the poster leaves.
fn stands_for_listing(agent: &AgentPubKey, listing: &Record, grant: &Option<ActionHash>) -> ExternResult<bool> {
  if *agent == author_of(listing) {
    return Ok(true);
  }
  let Some(org) = listing_organisation(listing) else {
    return Ok(false);
  };
  Ok(check_act(grant, agent, &Ability::ManageListings, &Some(org))?.is_ok())
}

/// The user an agreement names for its listing's side.
fn listing_side_user(agreement: &Agreement) -> &ActionHash {
  match agreement.listing_type {
    ListingType::Offer => &agreement.provider,
    ListingType::Request => &agreement.receiver,
  }
}

fn validate_term(term: &ExchangeTerm, side: &str) -> Option<ExchangeValidationError> {
  match term.resource_kind {
    ResourceKind::Gift | ResourceKind::Tbd => {
      if term.quantity.is_some() {
        return Some(ExchangeValidationError::TermGiftWithQuantity(side.to_string()));
      }
      if !term.resource_conforms_to.is_empty() {
        return Some(ExchangeValidationError::TermGiftConforms(side.to_string()));
      }
    }
    ResourceKind::Service | ResourceKind::Currency => {
      if term.resource_conforms_to.is_empty() {
        return Some(ExchangeValidationError::TermWithoutSpecification(side.to_string()));
      }
    }
  }
  if let Some(q) = &term.quantity {
    if let Some(problem) = decimal_problem(&q.value) {
      return Some(ExchangeValidationError::TermQuantityNotDecimal {
        side: side.to_string(),
        problem: problem.to_string(),
      });
    }
    if !is_positive(&q.value) || q.unit.is_empty() {
      return Some(ExchangeValidationError::TermQuantityInvalid(side.to_string()));
    }
  }
  None
}

// ---------------------------------------------------------------------------
// Entry rules
// ---------------------------------------------------------------------------

/// An interest names its author's own user, on a listing that exists, carries
/// its author's member grant (#378), and its author holds no other live
/// interest on that listing (#354). A withdrawn interest does not count, so a
/// member may show interest again after withdrawing.
fn validate_interest(
  action: &TypedAction<CreateData>,
  interest: &Interest,
) -> ExternResult<ValidateCallbackResult> {
  let author = action.author();
  if let Err(reason) = create_record(&interest.listing, "listing")? {
    return invalid(reason);
  }
  match agent_for_user(&interest.user)? {
    Ok(agent) if agent == *author => {}
    Ok(_) => return invalid(ExchangeValidationError::InterestForeignUser),
    Err(reason) => return invalid(reason),
  }
  if let Err(reason) = check_act(&interest.grant, author, &Ability::Participate, &None)? {
    return invalid(ExchangeValidationError::InterestIsRoleAct(reason.to_string()));
  }
  if live_interest_before(action, interest)? {
    return invalid(ExchangeValidationError::InterestAlreadyLive);
  }
  Ok(ValidateCallbackResult::Valid)
}

/// Whether the author already holds an interest in the same listing that they
/// have not withdrawn, earlier on their chain.
///
/// Reads from the action before this one back to the author's genesis. The
/// read is never bounded by a hash the interest carries: validation only checks
/// that `user` is a Create of the author's, so a bound taken from it could be
/// moved past the first interest by naming any later Create. The bound is a
/// position on the chain, not a time, so a backdated timestamp cannot slip under
/// it, and starting from the previous action keeps the read to actions already
/// on the chain. The chain comes newest first, so
/// a withdrawal is seen before the interest it withdraws.
fn live_interest_before(
  action: &TypedAction<CreateData>,
  interest: &Interest,
) -> ExternResult<bool> {
  let Some(prev_action) = action.header.prev_action.clone() else {
    return Ok(false);
  };
  let interest_type = AppEntryDef::try_from(UnitEntryTypes::Interest)?;
  let activity = must_get_agent_activity(
    action.author().clone(),
    ChainFilter::new(prev_action).include_cached_entries(),
  )?;
  let mut withdrawn: Vec<ActionHash> = Vec::new();
  for item in activity {
    let hash = item.action.as_hash().clone();
    match &item.action.hashed.content.data {
      ActionData::Delete(delete) => withdrawn.push(delete.deletes_address.clone()),
      ActionData::Create(create) => {
        let EntryType::App(def) = &create.entry_type else {
          continue;
        };
        if def.zome_index != interest_type.zome_index || def.entry_index != interest_type.entry_index {
          continue;
        }
        if withdrawn.contains(&hash) {
          continue;
        }
        let entry = match item.cached_entry {
          Some(entry) => entry,
          None => must_get_entry(create.entry_hash.clone())?.content,
        };
        if let Some(EntryTypes::Interest(earlier)) =
          EntryTypes::deserialize_from_type(def.zome_index, def.entry_index, &entry)?
        {
          if earlier.listing == interest.listing {
            return Ok(true);
          }
        }
      }
      _ => {}
    }
  }
  Ok(false)
}

/// An agreement points at an interest on the same listing. Its author is the
/// listing's author or the interest's author, and the counterparty is the
/// other. Provider and receiver are those two, assigned by listing type.
fn validate_agreement(action: &TypedAction<CreateData>, agreement: &Agreement) -> ExternResult<ValidateCallbackResult> {
  let author = action.author();
  let listing = match create_record(&agreement.listing, "listing")? {
    Ok(r) => r,
    Err(reason) => return invalid(reason),
  };
  let interest_record = match create_record(&agreement.interest, "interest")? {
    Ok(r) => r,
    Err(reason) => return invalid(reason),
  };
  let interest = match entry_of::<Interest>(&interest_record, "interest")? {
    Ok(i) => i,
    Err(reason) => return invalid(reason),
  };
  if interest.listing != agreement.listing {
    return invalid(ExchangeValidationError::AgreementListingMismatch);
  }
  if interest.listing_type != agreement.listing_type {
    return invalid(ExchangeValidationError::AgreementListingTypeMismatch);
  }

  let listing_author = author_of(&listing);
  let interest_author = author_of(&interest_record);
  if listing_author == interest_author {
    return invalid(ExchangeValidationError::SelfExchange);
  }
  // The listing's side is its poster or, on an organisation's listing, anyone
  // holding ManageListings there (ruling 52). A counter keeps the parties of the
  // proposal it answers, already checked, so only a first proposal is checked here.
  let listing_side = match agent_for_user(listing_side_user(agreement))? {
    Ok(a) => a,
    Err(reason) => return invalid(reason),
  };
  if agreement.counters.is_none() && !stands_for_listing(&listing_side, &listing, &agreement.listing_grant)? {
    return invalid(ExchangeValidationError::ListingSideCannotStand);
  }
  if listing_side == interest_author {
    return invalid(ExchangeValidationError::SelfExchange);
  }
  let other = if *author == listing_side {
    interest_author.clone()
  } else if *author == interest_author {
    listing_side.clone()
  } else if agreement.counters.is_some() && stands_for_listing(author, &listing, &agreement.listing_grant)? {
    // A counter written for the listing's side in its named party's place;
    // validate_counter checks the proposal was sent to that side.
    interest_author.clone()
  } else {
    return invalid(ExchangeValidationError::AgreementAuthorNotParty);
  };

  match agent_for_user(&agreement.counterparty)? {
    Ok(agent) if agent == other => {}
    Ok(_) => return invalid(ExchangeValidationError::CounterpartyNotOtherParty),
    Err(reason) => return invalid(reason),
  }

  let provider_agent = match agent_for_user(&agreement.provider)? {
    Ok(a) => a,
    Err(reason) => return invalid(reason),
  };
  let receiver_agent = match agent_for_user(&agreement.receiver)? {
    Ok(a) => a,
    Err(reason) => return invalid(reason),
  };
  let (expected_provider, expected_receiver) = match agreement.listing_type {
    ListingType::Offer => (listing_side.clone(), interest_author.clone()),
    ListingType::Request => (interest_author.clone(), listing_side.clone()),
  };
  if provider_agent != expected_provider || receiver_agent != expected_receiver {
    return invalid(ExchangeValidationError::PartiesMismatch);
  }

  if agreement.primary.direction != Direction::Provide
    || agreement.primary.resource_kind != ResourceKind::Service
  {
    return invalid(ExchangeValidationError::PrimaryNotService);
  }
  if agreement.reciprocal.direction != Direction::Receive {
    return invalid(ExchangeValidationError::ReciprocalNotReceived);
  }
  if let Some(reason) = validate_term(&agreement.primary, "primary") {
    return invalid(reason);
  }
  if let Some(reason) = validate_term(&agreement.reciprocal, "reciprocal") {
    return invalid(reason);
  }
  if agreement.medium.trim().is_empty() {
    return invalid(ExchangeValidationError::NoMedium);
  }
  if let Some(reason) = medium_problem(agreement, &listing, &receiver_agent)? {
    return invalid(reason);
  }
  if !is_revision_of(&agreement.listing_revision, &agreement.listing)? {
    return invalid(ExchangeValidationError::ListingRevisionOfOtherListing);
  }
  // Against this action's own timestamp: a counter is a new agreement, so its
  // window is checked when the counter is written, even when it copies the
  // proposal's.
  if let Some(problem) = timeframe_problem(&agreement.delivery_timeframe, action.timestamp()) {
    return invalid(problem);
  }
  if let Err(reason) = check_act(&agreement.grant, author, &Ability::Participate, &None)? {
    return invalid(ExchangeValidationError::AgreementIsRoleAct(reason.to_string()));
  }
  match &agreement.counters {
    None => Ok(ValidateCallbackResult::Valid),
    Some(countering) => validate_counter(action, agreement, countering),
  }
}

/// The agreement's medium and its return, against what the listing published (#234).
///
/// - The medium is an original medium of exchange that the listing names.
/// - The return fits it: a currency return needs a currency medium and is in the
///   agreement's medium; a service return needs Service Exchange and names an offer
///   written by the member who gives the return (the primary's receiver), by its
///   title; a gift needs a base medium other than Service Exchange. A return still
///   "to be decided" is refused: the propose page stopped writing one.
///
/// The medium's code and type are read from its original entry, which is sound because
/// a medium keeps both once written. Whether the offer is still active is a link, so
/// the coordinator checks that when the agreement is written.
fn medium_problem(
  agreement: &Agreement,
  listing: &Record,
  giver: &AgentPubKey,
) -> ExternResult<Option<ExchangeValidationError>> {
  let medium_record = must_get_valid_record(agreement.medium_hash.clone())?;
  if !matches!(medium_record.action().data, ActionData::Create(_)) || !writes(medium_record.action(), &MEDIUM_OF_EXCHANGE)? {
    return Ok(Some(ExchangeValidationError::MediumNotAMedium));
  }
  let named: ListingMediums = listing.entry().to_app_option().ok().flatten().unwrap_or_default();
  if !named.medium_of_exchange_hashes.contains(&agreement.medium_hash) {
    return Ok(Some(ExchangeValidationError::MediumNotOnListing));
  }
  let kind: MediumKind = medium_record.entry().to_app_option().ok().flatten().unwrap_or_default();
  // The label is the name of the revision the agreement names: a name is display
  // text an administrator may edit, so the original's alone would refuse a renamed one.
  if !is_revision_of(&agreement.medium_revision, &agreement.medium_hash)? {
    return Ok(Some(ExchangeValidationError::MediumRevisionOfOtherMedium));
  }
  let shown = match &agreement.medium_revision {
    Some(revision) => must_get_valid_record(revision.clone())?,
    None => medium_record.clone(),
  };
  let name: MediumName = shown.entry().to_app_option().ok().flatten().unwrap_or_default();
  if name.name != agreement.medium {
    return Ok(Some(ExchangeValidationError::MediumLabelMismatch));
  }
  let back = &agreement.reciprocal;
  if back.resource_kind != ResourceKind::Service && agreement.reciprocal_offer.is_some() {
    return Ok(Some(ExchangeValidationError::ReturnOfferUnexpected));
  }
  match back.resource_kind {
    ResourceKind::Tbd => Ok(Some(ExchangeValidationError::ReciprocalToBeDecided)),
    ResourceKind::Currency => {
      if !kind.is_currency() {
        return Ok(Some(ExchangeValidationError::CurrencyWithoutCurrencyMedium));
      }
      let in_medium = back.resource_conforms_to == agreement.medium
        && back.quantity.as_ref().is_none_or(|q| q.unit == agreement.medium);
      Ok((!in_medium).then_some(ExchangeValidationError::CurrencyNotInMedium))
    }
    ResourceKind::Gift => {
      Ok((kind.is_currency() || kind.is_service_exchange()).then_some(ExchangeValidationError::GiftUnderWrongMedium))
    }
    ResourceKind::Service => {
      if !kind.is_service_exchange() {
        return Ok(Some(ExchangeValidationError::ServiceWithoutServiceExchange));
      }
      let Some(offer_hash) = &agreement.reciprocal_offer else {
        return Ok(Some(ExchangeValidationError::ReturnOfferMissing));
      };
      let offer = must_get_valid_record(offer_hash.clone())?;
      if !matches!(offer.action().data, ActionData::Create(_)) || !writes(offer.action(), &OFFER)? {
        return Ok(Some(ExchangeValidationError::ReturnOfferNotAnOffer));
      }
      if offer.action().author() != giver {
        return Ok(Some(ExchangeValidationError::ReturnOfferNotGivers));
      }
      if !is_revision_of(&agreement.reciprocal_offer_revision, offer_hash)? {
        return Ok(Some(ExchangeValidationError::ReturnOfferRevisionOfOtherOffer));
      }
      let offer = match &agreement.reciprocal_offer_revision {
        Some(revision) => must_get_valid_record(revision.clone())?,
        None => offer,
      };
      let title: OfferTitle = offer.entry().to_app_option().ok().flatten().unwrap_or_default();
      Ok((title.title != back.resource_conforms_to).then_some(ExchangeValidationError::ReturnOfferTitleMismatch))
    }
  }
}

/// Whether `revision`, if named, is an `Update` whose chain roots at `original`. `None`
/// stands for the original itself. One walk back through validated records.
fn is_revision_of(revision: &Option<ActionHash>, original: &ActionHash) -> ExternResult<bool> {
  let Some(revision) = revision else { return Ok(true) };
  if !matches!(must_get_valid_record(revision.clone())?.action().data, ActionData::Update(_)) {
    return Ok(false);
  }
  Ok(matches!(utils::grants::chain_root(revision)?, Ok((root, _)) if &root == original))
}

/// A counter-proposal answers one proposal (#332, #333).
///
/// - It is written by the member that proposal was sent to.
/// - It carries that member's decline of the proposal, so a counter never
///   exists beside an open original.
/// - It is written immediately after that decline on the author's chain. A
///   chain is linear, so a decline is followed by one action only: one decline
///   can back one counter, and a negotiation cannot be forked into two.
/// - Everything except the two quantities and the timeframe is the same as the
///   proposal it answers, and at least one of those three differs. Anything
///   else needs a new listing.
fn validate_counter(
  action: &TypedAction<CreateData>,
  counter: &Agreement,
  countering: &Countering,
) -> ExternResult<ValidateCallbackResult> {
  let author = action.author();
  let (_, countered) = match agreement_at(&countering.agreement)? {
    Ok(pair) => pair,
    Err(reason) => return invalid(reason),
  };
  match agent_for_user(&countered.counterparty)? {
    Ok(agent) if agent == *author => {}
    Ok(_) if &countered.counterparty == listing_side_user(&countered) => {
      // Sent to the listing's side: anyone who stands for it may counter.
      let listing = match create_record(&countered.listing, "listing")? {
        Ok(r) => r,
        Err(reason) => return invalid(reason),
      };
      if !stands_for_listing(author, &listing, &counter.listing_grant)? {
        return invalid(ExchangeValidationError::CounterByNonRecipient);
      }
    }
    Ok(_) => return invalid(ExchangeValidationError::CounterByNonRecipient),
    Err(reason) => return invalid(reason),
  }
  if action.prev_action() != Some(&countering.decline) {
    return invalid(ExchangeValidationError::CounterNotAfterDecline);
  }

  let decline_record = match create_record(&countering.decline, "decline")? {
    Ok(r) => r,
    Err(reason) => return invalid(reason),
  };
  let decline = match entry_of::<Response>(&decline_record, "decline")? {
    Ok(r) => r,
    Err(reason) => return invalid(reason),
  };
  if decline.agreement != countering.agreement {
    return invalid(ExchangeValidationError::CounterDeclineOfOtherProposal);
  }
  if decline.accepted {
    return invalid(ExchangeValidationError::CounterDeclineAccepts);
  }
  if author_of(&decline_record) != *author {
    return invalid(ExchangeValidationError::CounterDeclineByOther);
  }

  match counter_terms_problem(counter, &countered) {
    Some(reason) => invalid(reason),
    None => Ok(ValidateCallbackResult::Valid),
  }
}

/// What is wrong with a counter's terms against the proposal it answers, if
/// anything. Pure, so it is unit-tested without a conductor.
pub fn counter_terms_problem(counter: &Agreement, countered: &Agreement) -> Option<ExchangeValidationError> {
  if counter.listing != countered.listing
    || counter.listing_type != countered.listing_type
    || counter.interest != countered.interest
    || counter.provider != countered.provider
    || counter.receiver != countered.receiver
    || counter.listing_revision != countered.listing_revision
  {
    return Some(ExchangeValidationError::CounterChangesParties);
  }
  if counter.medium != countered.medium
    || counter.medium_hash != countered.medium_hash
    || counter.medium_revision != countered.medium_revision
    || counter.terms != countered.terms
  {
    return Some(ExchangeValidationError::CounterChangesMediumOrTerms);
  }
  if !same_except_quantity(&counter.primary, &countered.primary)
    || !same_except_quantity(&counter.reciprocal, &countered.reciprocal)
    || counter.reciprocal_offer != countered.reciprocal_offer
    || counter.reciprocal_offer_revision != countered.reciprocal_offer_revision
  {
    return Some(ExchangeValidationError::CounterChangesServices);
  }
  if !same_unit(&counter.primary, &countered.primary)
    || !same_unit(&counter.reciprocal, &countered.reciprocal)
  {
    return Some(ExchangeValidationError::CounterChangesUnit);
  }
  if same_quantity(&counter.primary.quantity, &countered.primary.quantity)
    && same_quantity(&counter.reciprocal.quantity, &countered.reciprocal.quantity)
    && counter.delivery_timeframe == countered.delivery_timeframe
  {
    return Some(ExchangeValidationError::CounterChangesNothing);
  }
  None
}

/// Quantities are equal when both are absent, or both present with the same
/// amount (compared as numbers) and the same unit.
fn same_quantity(a: &Option<Quantity>, b: &Option<Quantity>) -> bool {
  match (a, b) {
    (None, None) => true,
    (Some(x), Some(y)) => same_amount(&x.value, &y.value) && x.unit == y.unit,
    _ => false,
  }
}

/// A quantity on both sides must be in the same unit, so "2 hours" cannot
/// become "2 days". Adding a quantity where there was none, or removing one,
/// is a change of quantity and stays allowed.
fn same_unit(a: &ExchangeTerm, b: &ExchangeTerm) -> bool {
  match (&a.quantity, &b.quantity) {
    (Some(x), Some(y)) => x.unit.trim() == y.unit.trim(),
    _ => true,
  }
}

fn same_except_quantity(a: &ExchangeTerm, b: &ExchangeTerm) -> bool {
  a.direction == b.direction
    && a.resource_conforms_to == b.resource_conforms_to
    && a.resource_kind == b.resource_kind
}

/// A response is written by the agreement's counterparty, once.
///
/// "Once" is checked on the author's own chain: every action they wrote before
/// this response is read, and an earlier response to the same agreement makes
/// this one invalid. An agent's chain is ordered and
/// can be read deterministically, unlike the network as a whole, so this is a
/// rule validation can enforce, not just the coordinator. Hiding the earlier
/// response by forking the chain is caught by Holochain itself.
fn validate_response(action: &TypedAction<CreateData>, response: &Response) -> ExternResult<ValidateCallbackResult> {
  let author = action.author();
  let (_, agreement) = match agreement_at(&response.agreement)? {
    Ok(pair) => pair,
    Err(reason) => return invalid(reason),
  };
  let listing = match create_record(&agreement.listing, "listing")? {
    Ok(r) => r,
    Err(reason) => return invalid(reason),
  };
  let interest = match create_record(&agreement.interest, "interest")? {
    Ok(record) => record,
    Err(reason) => return invalid(reason),
  };
  match agent_for_user(&agreement.counterparty)? {
    Ok(agent) if agent == *author => {}
    // Sent to the listing's side: anyone who stands for it may answer (ruling 52),
    // except the member whose interest the proposal is about, who would be
    // answering their own proposal. Two of them answering within seconds is
    // possible, since validation cannot see the other's answer; the app writes a
    // response only while there is none, and readers take the first (ruling 67).
    Ok(_)
      if &agreement.counterparty == listing_side_user(&agreement)
        && stands_for_listing(author, &listing, &response.listing_grant)? =>
    {
      if author_of(&interest) == *author {
        return invalid(ExchangeValidationError::ResponseToOwnProposal);
      }
    }
    Ok(_) => return invalid(ExchangeValidationError::ResponseByNonCounterparty),
    Err(reason) => return invalid(reason),
  }
  // The responder wrote the listing or the interest, which is on their chain
  // before any response to an agreement naming it can be, and bounds the read
  // below. Someone answering for an organisation's listing wrote neither, so
  // their whole chain is read: a cost paid only in that case.
  let own_record = if author_of(&listing) == *author {
    Some(agreement.listing.clone())
  } else if author_of(&interest) == *author {
    Some(agreement.interest.clone())
  } else {
    None
  };
  if responded_before(action, &response.agreement, own_record)? {
    return invalid(ExchangeValidationError::AlreadyResponded);
  }
  Ok(ValidateCallbackResult::Valid)
}

/// Whether the author already responded to `agreement` earlier on their chain.
///
/// Reads from the action before this one back to `own_record`, the responder's
/// own listing or interest: a response to this agreement cannot sit before it,
/// because the agreement names that record's hash. The bound is a position on
/// the chain, not a time, so a backdated timestamp cannot slip under it.
/// Starting from the previous action keeps the read to actions already on the
/// chain, never ones still being written in the same call. Only response
/// entries are fetched; every other action is skipped by its type.
fn responded_before(
  action: &TypedAction<CreateData>,
  agreement: &ActionHash,
  own_record: Option<ActionHash>,
) -> ExternResult<bool> {
  let response_type = AppEntryDef::try_from(UnitEntryTypes::Response)?;
  // Only the genesis DNA action has no predecessor; a create always does.
  let Some(previous) = action.prev_action().cloned() else {
    return Err(wasm_error!(WasmErrorInner::Guest(
      "a create has a previous action".to_string()
    )));
  };
  let activity = must_get_agent_activity(
    action.author().clone(),
    match own_record {
      Some(own) => ChainFilter::until_hash(previous, own).include_cached_entries(),
      None => ChainFilter::new(previous).include_cached_entries(),
    },
  )?;
  for item in activity {
    let ActionData::Create(create) = &item.action.hashed.content.data else {
      continue;
    };
    let EntryType::App(def) = &create.entry_type else {
      continue;
    };
    if def.zome_index != response_type.zome_index || def.entry_index != response_type.entry_index {
      continue;
    }
    let entry = match item.cached_entry {
      Some(entry) => entry,
      None => must_get_entry(create.entry_hash.clone())?.content,
    };
    if let Some(EntryTypes::Response(earlier)) =
      EntryTypes::deserialize_from_type(def.zome_index, def.entry_index, &entry)?
    {
      if earlier.agreement == *agreement {
        return Ok(true);
      }
    }
  }
  Ok(false)
}

/// Completions, reviews and cancellations are written by a party.
fn validate_party_entry(
  author: &AgentPubKey,
  agreement_hash: &ActionHash,
  listing_grant: &Option<ActionHash>,
  what: &str,
) -> ExternResult<ValidateCallbackResult> {
  let (_, agreement) = match agreement_at(agreement_hash)? {
    Ok(pair) => pair,
    Err(reason) => return invalid(reason),
  };
  let provider = match agent_for_user(&agreement.provider)? {
    Ok(a) => a,
    Err(reason) => return invalid(reason),
  };
  let receiver = match agent_for_user(&agreement.receiver)? {
    Ok(a) => a,
    Err(reason) => return invalid(reason),
  };
  if *author == provider || *author == receiver {
    return Ok(ValidateCallbackResult::Valid);
  }
  // Anyone who stands for an organisation's listing writes for its side.
  let listing = match create_record(&agreement.listing, "listing")? {
    Ok(r) => r,
    Err(reason) => return invalid(reason),
  };
  if stands_for_listing(author, &listing, listing_grant)? {
    Ok(ValidateCallbackResult::Valid)
  } else {
    invalid(ExchangeValidationError::PartyEntryByNonParty(what.to_string()))
  }
}

fn validate_review(author: &AgentPubKey, review: &Review) -> ExternResult<ValidateCallbackResult> {
  if review.rating > 5 {
    return invalid(ExchangeValidationError::RatingOutOfRange);
  }
  validate_party_entry(author, &review.agreement, &review.listing_grant, "review")
}

// ---------------------------------------------------------------------------
// Link rules. Every base is a Create of the right kind; every target is an
// entry of the right type. Deletes are refused: the record is append-only.
// ---------------------------------------------------------------------------

fn base_is_create(base: &AnyLinkableHash, what: &str) -> ExternResult<Result<(), ExchangeValidationError>> {
  let hash = match base.clone().into_action_hash() {
    Some(h) => h,
    None => return Ok(Err(ExchangeValidationError::LinkBaseNotActionHash(what.to_string()))),
  };
  Ok(create_record(&hash, what)?.map(|_| ()))
}

fn target_is<T: TryFrom<SerializedBytes, Error = SerializedBytesError>>(
  target: &AnyLinkableHash,
  what: &str,
) -> ExternResult<Result<(), ExchangeValidationError>> {
  let hash = match target.clone().into_action_hash() {
    Some(h) => h,
    None => return Ok(Err(ExchangeValidationError::LinkTargetNotActionHash(what.to_string()))),
  };
  let record = match create_record(&hash, what)? {
    Ok(r) => r,
    Err(reason) => return Ok(Err(reason)),
  };
  Ok(entry_of::<T>(&record, what)?.map(|_| ()))
}

/// The target of an `AgreementCounters` link is a counter whose `counters`
/// names the link's base, and the link is written by that counter's author.
fn counter_of(
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
  link_author: &AgentPubKey,
) -> ExternResult<Result<(), ExchangeValidationError>> {
  let (Some(base), Some(target)) = (base.clone().into_action_hash(), target.clone().into_action_hash()) else {
    return Ok(Err(ExchangeValidationError::CounterLinkEndsNotActionHashes));
  };
  let (counter_record, counter) = match agreement_at(&target)? {
    Ok(pair) => pair,
    Err(reason) => return Ok(Err(reason)),
  };
  if author_of(&counter_record) != *link_author {
    return Ok(Err(ExchangeValidationError::CounterLinkByOther));
  }
  match counter.counters {
    Some(c) if c.agreement == base => Ok(Ok(())),
    _ => Ok(Err(ExchangeValidationError::CounterLinkWrongTarget)),
  }
}

fn validate_link(
  link_type: LinkTypes,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
  author: &AgentPubKey,
) -> ExternResult<ValidateCallbackResult> {
  let base_check = match link_type {
    LinkTypes::ListingInterests | LinkTypes::ListingAgreements => base_is_create(base, "listing")?,
    LinkTypes::UserInterests | LinkTypes::UserAgreements => base_is_create(base, "user")?,
    _ => base_is_create(base, "agreement")?,
  };
  if let Err(reason) = base_check {
    return invalid(reason);
  }
  let target_check = match link_type {
    LinkTypes::ListingInterests | LinkTypes::UserInterests => target_is::<Interest>(target, "interest")?,
    LinkTypes::ListingAgreements | LinkTypes::UserAgreements => target_is::<Agreement>(target, "agreement")?,
    LinkTypes::AgreementResponses => target_is::<Response>(target, "response")?,
    LinkTypes::AgreementCompletions => target_is::<Completion>(target, "completion")?,
    LinkTypes::AgreementReviews => target_is::<Review>(target, "review")?,
    LinkTypes::AgreementCancellations => target_is::<Cancellation>(target, "cancellation")?,
    LinkTypes::AgreementCounters => counter_of(base, target, author)?,
  };
  if let Err(reason) = target_check {
    return invalid(reason);
  }
  Ok(ValidateCallbackResult::Valid)
}

// ---------------------------------------------------------------------------
// Routing. Every op reaches a rule; nothing falls through as valid by default
// except ops this zome has no opinion on.
// ---------------------------------------------------------------------------

/// Every rule for a new exchange entry, run for both ops of a create.
fn validate_create(action: &TypedAction<CreateData>, entry: EntryTypes) -> ExternResult<ValidateCallbackResult> {
  let author = action.author();
  match entry {
    EntryTypes::Interest(i) => validate_interest(action, &i),
    EntryTypes::Agreement(a) => validate_agreement(action, &a),
    EntryTypes::Response(r) => validate_response(action, &r),
    EntryTypes::Completion(c) => validate_party_entry(author, &c.agreement, &c.listing_grant, "completion"),
    EntryTypes::Review(r) => validate_review(author, &r),
    EntryTypes::Cancellation(c) => validate_party_entry(author, &c.agreement, &c.listing_grant, "cancellation"),
  }
}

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
      OpEntry::CreateEntry { app_entry, action } => validate_create(&action, app_entry),
      OpEntry::UpdateEntry { .. } => invalid(ExchangeValidationError::UpdateRefused),
      _ => Ok(ValidateCallbackResult::Valid),
    },
    FlatOp::CreateRecord(store_record) => match store_record {
      // The same rules again for the record op. Holochain sends the entry op
      // and the record op of a create to different authorities (by entry hash
      // and by action hash), and `must_get_valid_record` trusts the record
      // authority's verdict. Checking only the entry op would let a conductor
      // that skips its own validation get a forged record accepted by half the
      // network.
      OpRecord::CreateEntry { app_entry, action } => validate_create(&action, app_entry),
      // An interest may be withdrawn by its author; nothing else is deleted.
      OpRecord::DeleteEntry { action } => {
        let original = must_get_valid_record(action.deletes_address.clone())?;
        match original.entry().to_app_option::<Interest>() {
          Ok(Some(_)) => {
            if author_of(&original) == *action.author() {
              Ok(ValidateCallbackResult::Valid)
            } else {
              invalid(ExchangeValidationError::InterestWithdrawnByOther)
            }
          }
          _ => invalid(ExchangeValidationError::DeleteRefused),
        }
      }
      OpRecord::UpdateEntry { .. } => invalid(ExchangeValidationError::UpdateRefused),
      _ => Ok(ValidateCallbackResult::Valid),
    },
    // The same refusal for the authorities of the *original*: an update is also
    // delivered, as its own op, to whoever holds the record it changes, and
    // that authority never sees the two ops above.
    FlatOp::Update(OpUpdate::Entry { .. }) => invalid(ExchangeValidationError::UpdateRefused),
    FlatOp::Link(OpLink::CreateLink { link_type, action }) => validate_link(
      link_type,
      &action.base_address,
      &action.target_address,
      action.author(),
    ),
    FlatOp::Link(OpLink::DeleteLink { .. }) => invalid(ExchangeValidationError::LinkDeleteRefused),
    _ => Ok(ValidateCallbackResult::Valid),
  }
}

#[cfg(test)]
mod counter_tests {
  use super::*;

  fn hash(n: u8) -> ActionHash {
    ActionHash::from_raw_36(vec![n; 36])
  }

  fn proposal() -> Agreement {
    Agreement {
      listing: hash(1),
      listing_type: ListingType::Request,
      interest: hash(2),
      counterparty: hash(3),
      provider: hash(4),
      receiver: hash(3),
      primary: ExchangeTerm {
        direction: Direction::Provide,
        resource_conforms_to: "Gardening".into(),
        resource_kind: ResourceKind::Service,
        quantity: Some(Quantity { value: "3".into(), unit: "hours".into() }),
      },
      reciprocal: ExchangeTerm {
        direction: Direction::Receive,
        resource_conforms_to: "Time bank hours".into(),
        resource_kind: ResourceKind::Currency,
        quantity: Some(Quantity { value: "3".into(), unit: "Time bank hours".into() }),
      },
      medium: "Time bank hours".into(),
      medium_hash: hash(6),
      reciprocal_offer: None,
      medium_revision: None,
      reciprocal_offer_revision: None,
      listing_revision: None,
      terms: "".into(),
      delivery_timeframe: Timeframe::Preset(TimeframePreset::WithinTwoWeeks),
      counters: None,
      grant: Some(hash(9)),
      listing_grant: None,
    }
  }

  #[test]
  fn a_changed_quantity_or_timeframe_is_a_counter() {
    let mut c = proposal();
    c.primary.quantity = Some(Quantity { value: "5".into(), unit: "hours".into() });
    assert_eq!(counter_terms_problem(&c, &proposal()), None);
    let mut c = proposal();
    c.reciprocal.quantity = None;
    assert_eq!(counter_terms_problem(&c, &proposal()), None);
    let mut c = proposal();
    c.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
    assert_eq!(counter_terms_problem(&c, &proposal()), None);
  }

  #[test]
  fn an_unchanged_copy_is_not_a_counter() {
    assert!(counter_terms_problem(&proposal(), &proposal()).unwrap().to_string().contains("changes a quantity"));
  }

  #[test]
  fn the_listing_interest_and_parties_are_kept() {
    for change in [
      |a: &mut Agreement| a.listing = hash(9),
      |a: &mut Agreement| a.interest = hash(9),
      |a: &mut Agreement| a.provider = hash(9),
      |a: &mut Agreement| a.receiver = hash(9),
      |a: &mut Agreement| a.listing_type = ListingType::Offer,
      |a: &mut Agreement| a.listing_revision = Some(hash(9)),
    ] {
      let mut c = proposal();
      c.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
      change(&mut c);
      assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("listing, the interest"));
    }
  }

  /// A counter answers the proposal on the same terms it was made against: the medium
  /// revision whose name it shows and the return offer's revision.
  #[test]
  fn the_revisions_named_are_kept() {
    let mut c = proposal();
    c.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
    c.medium_revision = Some(hash(9));
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("medium"));
    let mut c = proposal();
    c.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
    c.reciprocal_offer_revision = Some(hash(9));
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("both services"));
  }

  #[test]
  fn the_medium_and_the_return_offer_are_kept() {
    let mut c = proposal();
    c.primary.quantity = Some(Quantity { value: "4".into(), unit: "hours".into() });
    c.medium_hash = hash(7);
    assert_eq!(counter_terms_problem(&c, &proposal()), Some(ExchangeValidationError::CounterChangesMediumOrTerms));
    let mut c = proposal();
    c.primary.quantity = Some(Quantity { value: "4".into(), unit: "hours".into() });
    c.reciprocal_offer = Some(hash(8));
    assert_eq!(counter_terms_problem(&c, &proposal()), Some(ExchangeValidationError::CounterChangesServices));
  }

  #[test]
  fn the_medium_and_terms_text_are_kept() {
    let mut c = proposal();
    c.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
    c.medium = "Pounds".into();
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("medium"));
    let mut c = proposal();
    c.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
    c.terms = "New words".into();
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("medium"));
  }

  #[test]
  fn both_directions_are_kept() {
    let mut c = proposal();
    c.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
    c.primary.direction = Direction::Receive;
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("both services"));
    let mut c = proposal();
    c.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
    c.reciprocal.direction = Direction::Provide;
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("both services"));
  }

  #[test]
  fn a_quantity_added_where_there_was_none_is_a_change() {
    let mut original = proposal();
    original.primary.quantity = None;
    let mut c = original.clone();
    c.primary.quantity = Some(Quantity { value: "1".into(), unit: "hours".into() });
    assert_eq!(counter_terms_problem(&c, &original), None);
  }

  #[test]
  fn the_counterparty_may_differ_since_the_roles_swap() {
    let mut c = proposal();
    c.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
    c.counterparty = hash(4);
    assert_eq!(counter_terms_problem(&c, &proposal()), None);
  }

  #[test]
  fn the_timeframe_is_compared_as_a_value() {
    // The same preset, written again, is not a change.
    let c = proposal();
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("changes a quantity"));
    // Another preset is.
    let mut c = proposal();
    c.delivery_timeframe = Timeframe::Preset(TimeframePreset::WithinAMonth);
    assert_eq!(counter_terms_problem(&c, &proposal()), None);
    // So is a window, and the same window again is not.
    let window = Timeframe::Dates { start: None, end: Timestamp::from_micros(1_900_000_000_000_000) };
    let mut original = proposal();
    original.delivery_timeframe = window.clone();
    let mut c = proposal();
    c.delivery_timeframe = window.clone();
    assert_eq!(counter_terms_problem(&c, &proposal()), None);
    assert!(counter_terms_problem(&c, &original).unwrap().to_string().contains("changes a quantity"));
  }

  #[test]
  fn each_quantity_keeps_its_unit() {
    let mut c = proposal();
    c.primary.quantity = Some(Quantity { value: "3".into(), unit: "days".into() });
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("unit"));
    let mut c = proposal();
    c.reciprocal.quantity = Some(Quantity { value: "5".into(), unit: "Pounds".into() });
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("unit"));
  }

  #[test]
  fn both_services_are_kept() {
    let mut c = proposal();
    c.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
    c.primary.resource_conforms_to = "Plumbing".into();
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("both services"));
    let mut c = proposal();
    c.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
    c.reciprocal.resource_kind = ResourceKind::Gift;
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("both services"));
  }

  #[test]
  fn the_same_amount_written_differently_is_not_a_change() {
    let mut c = proposal();
    c.primary.quantity = Some(Quantity { value: "3.00".into(), unit: "hours".into() });
    assert!(counter_terms_problem(&c, &proposal()).unwrap().to_string().contains("changes a quantity"));
    let mut original = proposal();
    original.primary.quantity = Some(Quantity { value: "1.5".into(), unit: "hours".into() });
    let mut c = original.clone();
    c.primary.quantity = Some(Quantity { value: "1.50".into(), unit: "hours".into() });
    assert!(counter_terms_problem(&c, &original).unwrap().to_string().contains("changes a quantity"));
    c.primary.quantity = Some(Quantity { value: "1.51".into(), unit: "hours".into() });
    assert_eq!(counter_terms_problem(&c, &original), None);
  }
}

#[cfg(test)]
mod decimal_tests {
  use super::*;

  #[test]
  fn a_term_quantity_must_be_positive_canonical_and_have_a_unit() {
    let term = |value: &str, unit: &str| ExchangeTerm {
      direction: Direction::Provide,
      resource_conforms_to: "Gardening".into(),
      resource_kind: ResourceKind::Service,
      quantity: Some(Quantity { value: value.into(), unit: unit.into() }),
    };
    assert_eq!(validate_term(&term("2.50", "hours"), "primary"), None);
    assert!(validate_term(&term("0", "hours"), "primary").unwrap().to_string().contains("positive"));
    assert!(validate_term(&term("1e3", "hours"), "primary").unwrap().to_string().contains("decimal"));
    assert!(validate_term(&term("2", ""), "primary").unwrap().to_string().contains("unit"));
  }
}

#[cfg(test)]
mod update_op_tests {
  use hdi::prelude::*;
  use utils::validation_harness::{set_zome_types, update_op_for_the_original};

  use crate::{validate, EntryTypes, Interest, LinkTypes, ListingType};

  /// Goes red if the `FlatOp::Update` arm is removed from `validate`.
  #[test]
  fn an_update_is_refused_on_the_op_the_original_receives() {
    set_zome_types(EntryTypes::ENUM_LEN, LinkTypes::ENUM_LEN);
    let interest: SerializedBytes = Interest {
      listing: ActionHash::from_raw_36(vec![1; 36]),
      listing_type: ListingType::Offer,
      user: ActionHash::from_raw_36(vec![2; 36]),
      grant: None,
    }
    .try_into()
    .unwrap();
    let verdict = validate(update_op_for_the_original(0, interest)).unwrap();
    assert_eq!(
      verdict,
      ValidateCallbackResult::Invalid("exchange records are append-only; nothing is updated".into())
    );
  }
}
