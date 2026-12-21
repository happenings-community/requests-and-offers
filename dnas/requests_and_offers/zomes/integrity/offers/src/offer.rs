use hdi::prelude::*;
use utils::{
  decimal::Quantity,
  errors::{invalid, OfferValidationError},
  grants::{check_act, Ability},
  listing_authority::ListingFacts,
  listing_rules::{amount_problem, time_estimate_problem, timeframe_problem},
  InteractionType, TimePreference, TimeZone, Timeframe,
};

/// A listing's state, shared by requests and offers (ruling 51).
pub use utils::listing_authority::ListingStatus;

/// Represents an Offer Entry with various attributes
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Offer {
  /// The title of the offer
  pub title: String,
  /// A detailed description of the offer
  pub description: String,
  /// The preferred time of day for the offer
  pub time_preference: TimePreference,
  /// The time zone for the offer
  pub time_zone: Option<TimeZone>,
  /// The interaction type for the offer
  pub interaction_type: InteractionType,
  /// Links related to the offer
  pub links: Vec<String>,
  /// When the offer is available: a preset or a window of dates (#380).
  #[serde(default)]
  pub timeframe: Option<Timeframe>,
  /// An estimate of the time the offered task takes, in hours, as an exact
  /// decimal ("2.5"), zero allowed. It describes the task and is never
  /// exchanged: the hours an agreement's service is measured in start from it,
  /// and hours as payment are a medium of exchange, carried by `amount`.
  #[serde(default)]
  pub time_estimate_hours: Option<String>,
  /// What the offer asks in payment, where it names a figure: an exact decimal
  /// above zero, in a unit: the name of a medium of exchange, as on an
  /// agreement (a currency, or a time-bank medium).
  #[serde(default)]
  pub amount: Option<Quantity>,
  /// The status of the offer (defaults to Active for new offers)
  #[serde(default)]
  pub status: ListingStatus,
  /// The grant this write rests on: a member grant held by the author on a
  /// create; on an update by someone other than the creator, the grant that
  /// lets them change, remove or restore it (`utils::listing_authority`).
  #[serde(default)]
  pub grant: Option<ActionHash>,
  /// The organisation this offer is posted for, by the original record of its
  /// `Organization`, or `None` for a personal offer. Set when posted, never
  /// changed: the offer is then the organisation's (rulings 29, 52).
  #[serde(default)]
  pub organization: Option<ActionHash>,
  /// The poster's grant for PostForOrganisation in `organization`, carried so
  /// validation can check it. Set with the organisation, never changed.
  #[serde(default)]
  pub organization_grant: Option<ActionHash>,
  /// Why the offer was removed or restored. Required when someone other than
  /// its creator does either; at most 500 bytes (ruling 51).
  #[serde(default)]
  pub status_reason: Option<String>,
  /// The offer's one service type, its subject: set at creation, the same on
  /// every revision (#257). Validation requires it and holds it fixed; see
  /// `utils::listings`. Optional only so the interface's input shape is
  /// unchanged: the coordinator fills it in.
  #[serde(default)]
  pub service_type_hash: Option<ActionHash>,
  /// The decision that approved `service_type_hash`: a `ServiceTypeStatus`
  /// entry whose state is `Approved`. Validation requires it on a create and
  /// holds it fixed on an update; see `utils::listings::check_approval`. The
  /// serde default is for decoding only: the coordinator fills it in.
  #[serde(default)]
  pub service_type_approval: Option<ActionHash>,
  /// The listing's mediums of exchange, part of its terms: one to
  /// eight (a gift names Free/Pay it Forward), each the original record of a
  /// `MediumOfExchange`, set at creation and the same on every revision. See
  /// `utils::listings`.
  #[serde(default)]
  pub medium_of_exchange_hashes: Vec<ActionHash>,
  /// The decision that approved each medium, in the same order: a
  /// `MediumOfExchangeStatus` entry whose state is `Approved`. The coordinator
  /// fills both lists; the serde default is for decoding only.
  #[serde(default)]
  pub medium_of_exchange_approvals: Vec<ActionHash>,
}


/// Validates an offer entry
pub fn validate_offer(offer: Offer) -> ExternResult<ValidateCallbackResult> {
  // Validate title
  if offer.title.is_empty() {
    return invalid(OfferValidationError::TitleEmpty);
  }

  // Validate description
  if offer.description.is_empty() {
    return invalid(OfferValidationError::DescriptionEmpty);
  }

  // Validate description length (1000 character limit)
  if offer.description.len() > 1000 {
    return invalid(OfferValidationError::DescriptionTooLong);
  }

  if let Some(problem) = time_estimate_problem(&offer.time_estimate_hours) {
    return invalid(problem);
  }
  if let Some(problem) = amount_problem(&offer.amount) {
    return invalid(problem);
  }

  Ok(ValidateCallbackResult::Valid)
}

/// The timeframe rule, run after the field rules and before the grant rule.
///
/// A window is checked against the writing action's own timestamp `at` when it
/// is set: on a create, and on an update that changes it. An update that leaves
/// the window as it was is not checked again, so an expired offer can still be
/// archived or edited. The version an update replaces (`update`) is read to see
/// whether the window changed.
pub fn validate_offer_timeframe(
  timeframe: &Option<Timeframe>,
  at: Timestamp,
  update: Option<&ActionHash>,
) -> ExternResult<ValidateCallbackResult> {
  let Some(timeframe) = timeframe else {
    return Ok(ValidateCallbackResult::Valid);
  };
  if let Some(replaced) = update {
    let record = must_get_valid_record(replaced.clone())?;
    let previous: Option<Offer> = record.entry().to_app_option().ok().flatten();
    let Some(previous) = previous else {
      return invalid(OfferValidationError::UpdateOfNonOffer);
    };
    if previous.timeframe.as_ref() == Some(timeframe) {
      return Ok(ValidateCallbackResult::Valid);
    }
  }
  match timeframe_problem(timeframe, at) {
    Some(problem) => invalid(problem),
    None => Ok(ValidateCallbackResult::Valid),
  }
}

/// The member grant a create needs, run after the field rules. Who may change,
/// remove or restore an offer is `utils::listing_authority`.
pub fn validate_offer_grant(
  grant: &Option<ActionHash>,
  author: &AgentPubKey,
  update: Option<&ActionHash>,
) -> ExternResult<ValidateCallbackResult> {
  if update.is_some() {
    return Ok(ValidateCallbackResult::Valid);
  }
  match check_act(grant, author, &Ability::Participate, &None)? {
    Ok(_) => Ok(ValidateCallbackResult::Valid),
    Err(reason) => invalid(OfferValidationError::PostIsRoleAct(reason.to_string())),
  }
}

/// The fields `utils::listing_authority` reads.
pub fn offer_facts(offer: &Offer) -> ListingFacts {
  ListingFacts {
    organization: offer.organization.clone(),
    organization_grant: offer.organization_grant.clone(),
    grant: offer.grant.clone(),
    status: offer.status.clone(),
    status_reason: offer.status_reason.clone(),
  }
}

/// Whether two revisions differ only in their status, its reason and the
/// writer's grant.
pub fn same_offer_content(a: &Offer, b: &Offer) -> bool {
  let plain = |x: &Offer| Offer {
    status: ListingStatus::Active,
    status_reason: None,
    grant: None,
    ..x.clone()
  };
  plain(a) == plain(b)
}
