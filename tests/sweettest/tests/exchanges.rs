//! Exchange record: interest, agreement, response, completion, review,
//! cancellation, with status derived from what exists.

use holochain::prelude::*;
use holochain::sweettest::*;
use requests_and_offers_sweettest::common::*;
use serde_json::{json, Value};

/// The coordinator's read model, mirrored here so Records deserialize as
/// Records; serde_json::Value cannot receive msgpack byte arrays.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct Exchange {
    agreement: Record,
    response: Option<Record>,
    provider_completion: Option<Record>,
    receiver_completion: Option<Record>,
    provider_review: Option<Record>,
    receiver_review: Option<Record>,
    cancellation: Option<Record>,
    status: String,
    countered_by: Option<ActionHash>,
    #[serde(default)]
    revised: bool,
}

/// The parts of an `Agreement` entry the counter tests read.
#[derive(Debug, Serialize, Deserialize)]
struct AgreementView {
    delivery_timeframe: Timeframe,
    counters: Option<CounteringView>,
}
holochain_serialized_bytes::holochain_serial!(AgreementView);

#[derive(Debug, Serialize, Deserialize)]
struct CounteringView {
    agreement: ActionHash,
    decline: ActionHash,
}

/// The parts of a `Response` entry the counter tests read.
#[derive(Debug, Serialize, Deserialize)]
struct ResponseView {
    accepted: bool,
    note: String,
}
holochain_serialized_bytes::holochain_serial!(ResponseView);

fn agreement_view(record: &Record) -> AgreementView {
    record.entry().to_app_option().unwrap().expect("agreement entry")
}

/// `preset` is a timeframe preset's name ("WithinAMonth"), sent as `{ "Preset": .. }`.
fn counter_input(agreement: &ActionHash, preset: &str) -> Value {
    json!({
        "agreement": agreement,
        "primary_quantity": { "value": "2", "unit": "h" },
        "reciprocal_quantity": null,
        "delivery_timeframe": { "Preset": preset }
    })
}

fn service_term(direction: &str, what: &str) -> Value {
    json!({
        "direction": direction,
        "resource_conforms_to": what,
        "resource_kind": "Service",
        "quantity": { "value": "2", "unit": "h" }
    })
}

fn gift_term() -> Value {
    json!({
        "direction": "Receive",
        "resource_conforms_to": "",
        "resource_kind": "Gift",
        "quantity": null
    })
}

/// A gift on an offer, under the listing's Free/Pay it Forward (`fpf`): the agreement
/// names a medium its listing names (#234).
fn agreement_input(listing: &ActionHash, interest: &ActionHash, fpf: &ActionHash) -> Value {
    json!({
        "listing": listing,
        "listing_type": "Offer",
        "interest": interest,
        "primary": service_term("Provide", "Web design"),
        "reciprocal": gift_term(),
        "medium": "Free/Pay it Forward",
        "medium_hash": fpf,
        "terms": "Two hours of design review over a call, agreed by phone.",
        "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
    })
}

fn status_of(exchange: &Exchange) -> &str {
    exchange.status.as_str()
}

/// Alice (progenitor, admin) creates an offer; both users accepted.
/// Returns (conductors, alice, bob, offer_hash, fpf), `fpf` being the offer's medium.
async fn setup_with_offer() -> (SweetConductorBatch, SweetCell, SweetCell, ActionHash, ActionHash) {
    let (conductors, alice, bob) = setup_two_agents_with_alice_as_progenitor().await;

    conductors[0]
        .call::<_, Record>(&alice.zome("users_organizations"), "create_user", sample_user("Alice"))
        .await;
    conductors[1]
        .call::<_, Record>(&bob.zome("users_organizations"), "create_user", sample_user("Bob"))
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let bob_links: Vec<Link> = conductors[1]
        .call(&bob.zome("users_organizations"), "get_agent_user", bob.agent_pubkey().clone())
        .await;
    let bob_user_hash = bob_links[0].target.clone().into_action_hash().unwrap();
    accept_entity(&conductors[0], &alice, ENTITY_USERS, bob_user_hash).await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // A listing names one service type.
    let st_record: Record = conductors[0]
        .call(
            &alice.zome("service_types"),
            "create_service_type",
            sample_service_type("Web Design Review"),
        )
        .await;
    let st_hash = st_record.signed_action.hashed.hash.clone();
    let fpf = a_medium(&conductors[0], &alice, "PIF", "Free/Pay it Forward").await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let offer: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Web design review", st_hash.clone(), fpf.clone()))
        .await;
    let offer_hash = offer.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    (conductors, alice, bob, offer_hash, fpf)
}

#[tokio::test(flavor = "multi_thread")]
async fn exchange_lifecycle_from_interest_to_reviewed() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;

    // Bob marks interest; Alice sees it on her listing.
    let interest: Record = conductors[1]
        .call(
            &bob.zome("exchanges"),
            "create_interest",
            json!({ "listing": offer_hash, "listing_type": "Offer" }),
        )
        .await;
    let interest_hash = interest.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let interests: Vec<Record> = conductors[0]
        .call(&alice.zome("exchanges"), "get_interests_for_listing", offer_hash.clone())
        .await;
    assert_eq!(interests.len(), 1, "Alice sees Bob's interest on her listing");

    // They talk off-app. Bob writes it up: either party may.
    let agreement: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_agreement", agreement_input(&offer_hash, &interest_hash, &fpf))
        .await;
    let agreement_hash = agreement.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let ex: Exchange = conductors[0]
        .call(&alice.zome("exchanges"), "get_exchange", agreement_hash.clone())
        .await;
    assert_eq!(status_of(&ex), "Proposed");

    // Alice, the counterparty, accepts.
    let _: Record = conductors[0]
        .call(
            &alice.zome("exchanges"),
            "respond_to_agreement",
            json!({ "agreement": agreement_hash, "accepted": true, "note": "Looking forward to it." }),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let ex: Exchange = conductors[1]
        .call(&bob.zome("exchanges"), "get_exchange", agreement_hash.clone())
        .await;
    assert_eq!(status_of(&ex), "Agreed");

    // Alice provides (it is her offer) and marks done first.
    let _: Record = conductors[0]
        .call(&alice.zome("exchanges"), "complete_agreement", agreement_hash.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let ex: Exchange = conductors[1]
        .call(&bob.zome("exchanges"), "get_exchange", agreement_hash.clone())
        .await;
    assert_eq!(status_of(&ex), "OneSideDone");

    // Bob marks done; both signed the same agreement as complete.
    let _: Record = conductors[1]
        .call(&bob.zome("exchanges"), "complete_agreement", agreement_hash.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let ex: Exchange = conductors[0]
        .call(&alice.zome("exchanges"), "get_exchange", agreement_hash.clone())
        .await;
    assert_eq!(status_of(&ex), "Complete");
    assert!(ex.provider_completion.is_some() && ex.receiver_completion.is_some());

    // Both review.
    for (i, cell) in [(0usize, &alice), (1usize, &bob)] {
        let _: Record = conductors[i]
            .call(
                &cell.zome("exchanges"),
                "review_agreement",
                json!({ "agreement": agreement_hash, "rating": 5, "on_time": true, "as_agreed": true, "comment": "Great." }),
            )
            .await;
    }
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let ex: Exchange = conductors[1]
        .call(&bob.zome("exchanges"), "get_exchange", agreement_hash.clone())
        .await;
    assert_eq!(status_of(&ex), "Reviewed");

    // Each party's dashboard holds the one exchange.
    let mine: Vec<Exchange> = conductors[0].call(&alice.zome("exchanges"), "get_my_exchanges", ()).await;
    let theirs: Vec<Exchange> = conductors[1].call(&bob.zome("exchanges"), "get_my_exchanges", ()).await;
    assert_eq!(mine.len(), 1);
    assert_eq!(theirs.len(), 1);
}

/// Either party may mark their part done first. The zome takes a completion
/// from whoever is ready, so the status has to reflect one side being done
/// whichever side that is - not only the provider.
#[tokio::test(flavor = "multi_thread")]
async fn the_receiver_may_mark_done_first() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;

    let interest: Record = conductors[1]
        .call(
            &bob.zome("exchanges"),
            "create_interest",
            json!({ "listing": offer_hash, "listing_type": "Offer" }),
        )
        .await;
    let interest_hash = interest.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let agreement: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_agreement", agreement_input(&offer_hash, &interest_hash, &fpf))
        .await;
    let agreement_hash = agreement.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let _: Record = conductors[0]
        .call(
            &alice.zome("exchanges"),
            "respond_to_agreement",
            json!({ "agreement": agreement_hash, "accepted": true, "note": "Yes." }),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Bob receives on Alice's offer, and marks his part done before she does.
    let _: Record = conductors[1]
        .call(&bob.zome("exchanges"), "complete_agreement", agreement_hash.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let ex: Exchange = conductors[0]
        .call(&alice.zome("exchanges"), "get_exchange", agreement_hash.clone())
        .await;
    assert!(ex.receiver_completion.is_some(), "Bob's completion is recorded");
    assert_ne!(
        status_of(&ex),
        "Agreed",
        "one side is done, so the exchange is no longer merely agreed"
    );
    assert_eq!(status_of(&ex), "OneSideDone");

    // Alice marks hers; both are in, and it completes as usual.
    let _: Record = conductors[0]
        .call(&alice.zome("exchanges"), "complete_agreement", agreement_hash.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let ex: Exchange = conductors[1]
        .call(&bob.zome("exchanges"), "get_exchange", agreement_hash.clone())
        .await;
    assert_eq!(status_of(&ex), "Complete");
}

#[tokio::test(flavor = "multi_thread")]
async fn agreement_declined_by_the_counterparty() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;

    let interest: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer_hash, "listing_type": "Offer" }))
        .await;
    let interest_hash = interest.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Alice writes it up this time; Bob is the counterparty and declines.
    let agreement: Record = conductors[0]
        .call(&alice.zome("exchanges"), "create_agreement", agreement_input(&offer_hash, &interest_hash, &fpf))
        .await;
    let agreement_hash = agreement.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let _: Record = conductors[1]
        .call(
            &bob.zome("exchanges"),
            "respond_to_agreement",
            json!({ "agreement": agreement_hash, "accepted": false, "note": "Timing does not work." }),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let ex: Exchange = conductors[0]
        .call(&alice.zome("exchanges"), "get_exchange", agreement_hash.clone())
        .await;
    assert_eq!(status_of(&ex), "Declined");

    // A declined agreement cannot be completed.
    let done = conductors[0]
        .call_fallible::<_, Record>(&alice.zome("exchanges"), "complete_agreement", agreement_hash)
        .await;
    assert!(done.is_err(), "completion of a declined agreement must be refused");
}

#[tokio::test(flavor = "multi_thread")]
async fn agreement_cancelled_after_acceptance() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;

    let interest: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer_hash, "listing_type": "Offer" }))
        .await;
    let interest_hash = interest.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let agreement: Record = conductors[0]
        .call(&alice.zome("exchanges"), "create_agreement", agreement_input(&offer_hash, &interest_hash, &fpf))
        .await;
    let agreement_hash = agreement.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let _: Record = conductors[1]
        .call(
            &bob.zome("exchanges"),
            "respond_to_agreement",
            json!({ "agreement": agreement_hash, "accepted": true, "note": "" }),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Bob cancels; either party may.
    let _: Record = conductors[1]
        .call(
            &bob.zome("exchanges"),
            "cancel_agreement",
            json!({ "agreement": agreement_hash, "note": "Something came up." }),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let ex: Exchange = conductors[0]
        .call(&alice.zome("exchanges"), "get_exchange", agreement_hash.clone())
        .await;
    assert_eq!(status_of(&ex), "Cancelled");

    let done = conductors[0]
        .call_fallible::<_, Record>(&alice.zome("exchanges"), "complete_agreement", agreement_hash)
        .await;
    assert!(done.is_err(), "completion of a cancelled agreement must be refused");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_withdrawn_proposal_cannot_be_answered() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;

    let interest: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer_hash, "listing_type": "Offer" }))
        .await;
    let interest_hash = interest.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Alice proposes, then withdraws before Bob has answered.
    let agreement: Record = conductors[0]
        .call(&alice.zome("exchanges"), "create_agreement", agreement_input(&offer_hash, &interest_hash, &fpf))
        .await;
    let agreement_hash = agreement.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let _: Record = conductors[0]
        .call(
            &alice.zome("exchanges"),
            "cancel_agreement",
            json!({ "agreement": agreement_hash, "note": "Withdrawn by the proposer" }),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Bob's accept, and a decline too, must be refused rather than stored.
    for accepted in [true, false] {
        let response = conductors[1]
            .call_fallible::<_, Record>(
                &bob.zome("exchanges"),
                "respond_to_agreement",
                json!({ "agreement": agreement_hash, "accepted": accepted, "note": "" }),
            )
            .await;
        assert!(response.is_err(), "a response to a withdrawn proposal must be refused (accepted: {accepted})");
    }

    let ex: Exchange = conductors[1]
        .call(&bob.zome("exchanges"), "get_exchange", agreement_hash)
        .await;
    assert_eq!(status_of(&ex), "Cancelled");
    assert!(ex.response.is_none(), "no response may be stored on a withdrawn proposal");
}

#[tokio::test(flavor = "multi_thread")]
async fn exchange_refusals() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;

    // A member cannot register interest in their own listing.
    let own = conductors[0]
        .call_fallible::<_, Record>(
            &alice.zome("exchanges"),
            "create_interest",
            json!({ "listing": offer_hash, "listing_type": "Offer" }),
        )
        .await;
    assert!(own.is_err(), "interest in your own listing must be refused");

    let interest: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer_hash, "listing_type": "Offer" }))
        .await;
    let interest_hash = interest.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Bob writes the agreement, so Bob is not its counterparty and cannot respond to it.
    let agreement: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_agreement", agreement_input(&offer_hash, &interest_hash, &fpf))
        .await;
    let agreement_hash = agreement.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let self_response = conductors[1]
        .call_fallible::<_, Record>(
            &bob.zome("exchanges"),
            "respond_to_agreement",
            json!({ "agreement": agreement_hash, "accepted": true, "note": "" }),
        )
        .await;
    assert!(self_response.is_err(), "the author of an agreement cannot respond to it");

    // Completion before acceptance is refused.
    let early = conductors[0]
        .call_fallible::<_, Record>(&alice.zome("exchanges"), "complete_agreement", agreement_hash.clone())
        .await;
    assert!(early.is_err(), "completion before acceptance must be refused");

    // Alice accepts once; a second response is refused.
    let _: Record = conductors[0]
        .call(
            &alice.zome("exchanges"),
            "respond_to_agreement",
            json!({ "agreement": agreement_hash, "accepted": true, "note": "" }),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let second = conductors[0]
        .call_fallible::<_, Record>(
            &alice.zome("exchanges"),
            "respond_to_agreement",
            json!({ "agreement": agreement_hash, "accepted": true, "note": "" }),
        )
        .await;
    assert!(second.is_err(), "a second response must be refused");

    // A party completes once; a second completion by the same party is refused.
    let _: Record = conductors[0]
        .call(&alice.zome("exchanges"), "complete_agreement", agreement_hash.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let again = conductors[0]
        .call_fallible::<_, Record>(&alice.zome("exchanges"), "complete_agreement", agreement_hash.clone())
        .await;
    assert!(again.is_err(), "a second completion by the same party must be refused");

    // A rating above five is refused by validation.
    let bad_review = conductors[0]
        .call_fallible::<_, Record>(
            &alice.zome("exchanges"),
            "review_agreement",
            json!({ "agreement": agreement_hash, "rating": 6, "on_time": true, "as_agreed": true, "comment": "" }),
        )
        .await;
    assert!(bad_review.is_err(), "a rating above five must be refused");
}

/// A quantity is a canonical decimal string; validation refuses anything else
/// and accepts the well-formed spellings, trailing zeros included.
#[tokio::test(flavor = "multi_thread")]
async fn a_quantity_must_be_a_canonical_decimal() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;

    let interest: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer_hash, "listing_type": "Offer" }))
        .await;
    let interest_hash = interest.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let with_value = |value: Value| {
        let mut input = agreement_input(&offer_hash, &interest_hash, &fpf);
        input["primary"]["quantity"]["value"] = value;
        input
    };

    // Each malformed spelling is refused, and the refusal names the rule.
    for bad in ["", "-1", "1e3", ".5", "5.", "01", "1,5", "NaN", "0", "0.0", "1.1234567", "9999999999"] {
        let result = conductors[0]
            .call_fallible::<_, Record>(&alice.zome("exchanges"), "create_agreement", with_value(json!(bad)))
            .await;
        let error = format!("{:?}", result.expect_err(&format!("{bad:?} must be refused")));
        // Zero is well formed but not positive; everything else is malformed.
        let rule = if matches!(bad, "0" | "0.0") { "quantity must be positive" } else { "quantity is not a decimal" };
        assert!(error.contains(rule), "{bad:?} was refused, but not by the rule {rule:?}: {error}");
    }

    // A float on the wire is no longer a quantity at all.
    let float = conductors[0]
        .call_fallible::<_, Record>(&alice.zome("exchanges"), "create_agreement", with_value(json!(2.5)))
        .await;
    assert!(float.is_err(), "a number is not a quantity");

    // Well-formed spellings are accepted, one after the other (a refused write keeps nothing).
    for good in ["2", "2.50", "0.05", "999999999.999999"] {
        conductors[0]
            .call_fallible::<_, Record>(&alice.zome("exchanges"), "create_agreement", with_value(json!(good)))
            .await
            .unwrap_or_else(|e| panic!("{good:?} must be accepted: {e:?}"));
    }
}

/// A counter declines the proposal and answers it in one call, and each round
/// names the one before it, so a negotiation reads as a chain (#333).
#[tokio::test(flavor = "multi_thread")]
async fn counter_proposals_form_a_chain() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;

    let interest: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer_hash, "listing_type": "Offer" }))
        .await;
    let interest_hash = interest.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Alice proposes; Bob is the counterparty.
    let first: Record = conductors[0]
        .call(&alice.zome("exchanges"), "create_agreement", agreement_input(&offer_hash, &interest_hash, &fpf))
        .await;
    let first_hash = first.signed_action.hashed.hash.clone();
    assert!(agreement_view(&first).counters.is_none(), "a first proposal counters nothing");
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Bob counters with a different timeframe.
    let second: Record = conductors[1]
        .call(&bob.zome("exchanges"), "counter_agreement", counter_input(&first_hash, "WithinAMonth"))
        .await;
    let second_hash = second.signed_action.hashed.hash.clone();
    let second_view = agreement_view(&second);
    assert_eq!(
        second_view.delivery_timeframe,
        Timeframe::Preset(TimeframePreset::WithinAMonth)
    );
    let countering = second_view.counters.expect("a counter names what it answers");
    assert_eq!(countering.agreement, first_hash);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // The original is declined with the counter's note, by Bob, and points forward.
    let first_ex: Exchange = conductors[0]
        .call(&alice.zome("exchanges"), "get_exchange", first_hash.clone())
        .await;
    assert_eq!(status_of(&first_ex), "Declined");
    let response = first_ex.response.expect("the original carries the decline");
    assert_eq!(response.signed_action.hashed.hash, countering.decline);
    let response_view: ResponseView = response.entry().to_app_option().unwrap().expect("response entry");
    assert!(!response_view.accepted);
    assert_eq!(response_view.note, "Countered with a new proposal");
    assert_eq!(first_ex.countered_by, Some(second_hash.clone()));

    // The counter is open, and Alice is now the one to answer it: she counters back.
    let second_ex: Exchange = conductors[0]
        .call(&alice.zome("exchanges"), "get_exchange", second_hash.clone())
        .await;
    assert_eq!(status_of(&second_ex), "Proposed");
    let third: Record = conductors[0]
        .call(&alice.zome("exchanges"), "counter_agreement", counter_input(&second_hash, "Flexible"))
        .await;
    let third_hash = third.signed_action.hashed.hash.clone();
    assert_eq!(agreement_view(&third).counters.expect("counter").agreement, second_hash);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Bob accepts the third round; the chain reads first -> second -> third.
    let _: Record = conductors[1]
        .call(
            &bob.zome("exchanges"),
            "respond_to_agreement",
            json!({ "agreement": third_hash, "accepted": true, "note": "" }),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let second_ex: Exchange = conductors[1]
        .call(&bob.zome("exchanges"), "get_exchange", second_hash.clone())
        .await;
    assert_eq!(status_of(&second_ex), "Declined");
    assert_eq!(second_ex.countered_by, Some(third_hash.clone()));
    let third_ex: Exchange = conductors[1]
        .call(&bob.zome("exchanges"), "get_exchange", third_hash)
        .await;
    assert_eq!(status_of(&third_ex), "Agreed");
    assert_eq!(third_ex.countered_by, None);
}

/// Who may counter, and when; and a counter that changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn counter_refusals() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;

    let interest: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer_hash, "listing_type": "Offer" }))
        .await;
    let interest_hash = interest.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let proposal: Record = conductors[0]
        .call(&alice.zome("exchanges"), "create_agreement", agreement_input(&offer_hash, &interest_hash, &fpf))
        .await;
    let proposal_hash = proposal.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // The proposal's author cannot counter it.
    let own = conductors[0]
        .call_fallible::<_, Record>(&alice.zome("exchanges"), "counter_agreement", counter_input(&proposal_hash, "Flexible"))
        .await;
    assert!(own.is_err(), "the author of a proposal cannot counter it");

    // A counter that changes nothing is refused, by validation.
    let unchanged = conductors[1]
        .call_fallible::<_, Record>(
            &bob.zome("exchanges"),
            "counter_agreement",
            counter_input(&proposal_hash, "WithinTwoWeeks"),
        )
        .await;
    let refusal = format!("{:?}", unchanged.expect_err("a counter must change a quantity or the timeframe"));
    assert!(refusal.contains("changes a quantity or the timeframe"), "refused, but not by the counter rule: {refusal}");

    // The same amount spelled with trailing zeros is still no change: amounts
    // compare as numbers, not as strings.
    let mut respelled = counter_input(&proposal_hash, "WithinTwoWeeks");
    respelled["primary_quantity"]["value"] = json!("2.00");
    let respelled = conductors[1]
        .call_fallible::<_, Record>(&bob.zome("exchanges"), "counter_agreement", respelled)
        .await;
    let refusal = format!("{:?}", respelled.expect_err("\"2.00\" is the same amount as \"2\", so it is no counter"));
    assert!(refusal.contains("changes a quantity or the timeframe"), "refused, but not by the counter rule: {refusal}");

    // Once the proposal is accepted it cannot be countered.
    let _: Record = conductors[1]
        .call(
            &bob.zome("exchanges"),
            "respond_to_agreement",
            json!({ "agreement": proposal_hash, "accepted": true, "note": "" }),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let late = conductors[1]
        .call_fallible::<_, Record>(&bob.zome("exchanges"), "counter_agreement", counter_input(&proposal_hash, "Flexible"))
        .await;
    assert!(late.is_err(), "an answered proposal cannot be countered");
    let ex: Exchange = conductors[0]
        .call(&alice.zome("exchanges"), "get_exchange", proposal_hash)
        .await;
    assert_eq!(status_of(&ex), "Agreed", "a refused counter leaves the proposal as it was");
    assert_eq!(ex.countered_by, None);
}

// ---------------------------------------------------------------------------
// Counter-proposals through the app's own calls, with three members (#333).
// ---------------------------------------------------------------------------

struct Three {
    conductors: SweetConductorBatch,
    alice: SweetCell,
    bob: SweetCell,
    carol: SweetCell,
    /// The approved service type every listing here names (a listing names one since #256).
    service_type: ActionHash,
    medium: ActionHash,
    /// "Time bank hours", a currency medium, for the currency agreements.
    currency: ActionHash,
}

impl Three {
    async fn sync(&self) {
        await_consistency_s(30, [&self.alice, &self.bob, &self.carol]).await.unwrap();
    }
}

async fn user_of(conductor: &SweetConductor, cell: &SweetCell) -> ActionHash {
    let links: Vec<Link> = conductor
        .call(&cell.zome("users_organizations"), "get_agent_user", cell.agent_pubkey().clone())
        .await;
    links[0].target.clone().into_action_hash().unwrap()
}

/// Alice (admin) and Bob accepted; Carol accepted only when `carol_accepted`.
async fn three_members(carol_accepted: bool) -> Three {
    let (conductors, mut cells) = setup_agents_with_alice_as_progenitor(3, false).await;
    let carol = cells.pop().unwrap();
    let bob = cells.pop().unwrap();
    let alice = cells.pop().unwrap();
    for (i, (cell, name)) in [(&alice, "Alice"), (&bob, "Bob"), (&carol, "Carol")].into_iter().enumerate() {
        conductors[i]
            .call::<_, Record>(&cell.zome("users_organizations"), "create_user", sample_user(name))
            .await;
    }
    await_consistency_s(30, [&alice, &bob, &carol]).await.unwrap();
    let mut accept = vec![(1, &bob)];
    if carol_accepted {
        accept.push((2, &carol));
    }
    for (i, cell) in accept {
        let user = user_of(&conductors[i], cell).await;
        accept_entity(&conductors[0], &alice, ENTITY_USERS, user).await;
    }
    await_consistency_s(30, [&alice, &bob, &carol]).await.unwrap();
    // A listing names one service type; a progenitor's lands approved.
    let service_type: Record = conductors[0]
        .call(&alice.zome("service_types"), "create_service_type", sample_service_type("Gardening"))
        .await;
    let service_type = service_type.signed_action.hashed.hash.clone();
    let medium = a_medium(&conductors[0], &alice, "PIF", "Free/Pay it Forward").await;
    let currency = a_currency(&conductors[0], &alice, "TBH", "Time bank hours").await;
    await_consistency_s(30, [&alice, &bob, &carol]).await.unwrap();
    Three { conductors, alice, bob, carol, service_type, medium, currency }
}

/// Paid in Time bank hours, the listing's currency medium (`currency`).
fn currency_agreement(listing: &ActionHash, listing_type: &str, interest: &ActionHash, currency: &ActionHash) -> Value {
    json!({
        "listing": listing,
        "listing_type": listing_type,
        "interest": interest,
        "primary": service_term("Provide", "Gardening"),
        "reciprocal": {
            "direction": "Receive",
            "resource_conforms_to": "Time bank hours",
            "resource_kind": "Currency",
            "quantity": { "value": "2", "unit": "Time bank hours" }
        },
        "medium": "Time bank hours",
        "medium_hash": currency,
        "terms": "",
        "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
    })
}

/// On a request the roles swap: the interested member provides. Countering
/// works the same way, and each permitted change works on its own.
#[tokio::test(flavor = "multi_thread")]
async fn counters_on_a_request_and_each_permitted_change() {
    let t = three_members(true).await;
    // Alice requests, paying in Time bank hours; Bob offers to help.
    let request: Record = t.conductors[0]
        .call(&t.alice.zome("requests"), "create_request", sample_request("Garden help", t.service_type.clone(), t.currency.clone()))
        .await;
    let request = request.signed_action.hashed.hash.clone();
    t.sync().await;
    let interest: Record = t.conductors[1]
        .call(&t.bob.zome("exchanges"), "create_interest", json!({ "listing": request, "listing_type": "Request" }))
        .await;
    let interest = interest.signed_action.hashed.hash.clone();
    t.sync().await;

    let changes = [
        ("the primary quantity", json!({ "value": "5", "unit": "h" }), json!({ "value": "2", "unit": "Time bank hours" }), "WithinTwoWeeks"),
        ("the return quantity", json!({ "value": "2", "unit": "h" }), json!({ "value": "6", "unit": "Time bank hours" }), "WithinTwoWeeks"),
        ("both quantities to none", Value::Null, Value::Null, "WithinTwoWeeks"),
        ("the timeframe", json!({ "value": "2", "unit": "h" }), json!({ "value": "2", "unit": "Time bank hours" }), "Flexible"),
    ];
    for (what, primary, reciprocal, timeframe) in changes {
        // Alice proposes to Bob; Bob counters with one change.
        let proposal: Record = t.conductors[0]
            .call(&t.alice.zome("exchanges"), "create_agreement", currency_agreement(&request, "Request", &interest, &t.currency))
            .await;
        let proposal = proposal.signed_action.hashed.hash.clone();
        t.sync().await;
        let counter = t.conductors[1]
            .call_fallible::<_, Record>(
                &t.bob.zome("exchanges"),
                "counter_agreement",
                json!({
                    "agreement": proposal,
                    "primary_quantity": primary,
                    "reciprocal_quantity": reciprocal,
                    "delivery_timeframe": { "Preset": timeframe }
                }),
            )
            .await
            .unwrap_or_else(|e| panic!("a counter changing only {what} must be accepted: {e:?}"));
        let view = agreement_view(&counter);
        assert_eq!(view.counters.expect("counters").agreement, proposal, "{what}");
        t.sync().await;
    }
}

/// Two negotiations between the same pair on the same listing stay separate:
/// each counter names its own proposal, and each proposal points at its own.
#[tokio::test(flavor = "multi_thread")]
async fn parallel_negotiations_stay_separate() {
    let t = three_members(true).await;
    let offer: Record = t.conductors[0]
        .call(&t.alice.zome("offers"), "create_offer", sample_offer("Web design review", t.service_type.clone(), t.medium.clone()))
        .await;
    let offer = offer.signed_action.hashed.hash.clone();
    t.sync().await;
    let interest: Record = t.conductors[1]
        .call(&t.bob.zome("exchanges"), "create_interest", json!({ "listing": offer, "listing_type": "Offer" }))
        .await;
    let interest = interest.signed_action.hashed.hash.clone();
    t.sync().await;

    let mut proposals = Vec::new();
    for _ in 0..2 {
        let r: Record = t.conductors[0]
            .call(&t.alice.zome("exchanges"), "create_agreement", agreement_input(&offer, &interest, &t.medium))
            .await;
        proposals.push(r.signed_action.hashed.hash.clone());
    }
    t.sync().await;

    let mut counters = Vec::new();
    for (p, timeframe) in proposals.iter().zip(["WithinAMonth", "Flexible"]) {
        let c: Record = t.conductors[1]
            .call(&t.bob.zome("exchanges"), "counter_agreement", counter_input(p, timeframe))
            .await;
        counters.push(c);
    }
    t.sync().await;

    for (p, c) in proposals.iter().zip(&counters) {
        let c_hash = c.signed_action.hashed.hash.clone();
        assert_eq!(agreement_view(c).counters.expect("counters").agreement, *p);
        let ex: Exchange = t.conductors[0].call(&t.alice.zome("exchanges"), "get_exchange", p.clone()).await;
        assert_eq!(ex.countered_by, Some(c_hash));
        assert_eq!(status_of(&ex), "Declined");
    }
    assert_ne!(
        counters[0].signed_action.hashed.hash, counters[1].signed_action.hashed.hash,
        "two counters, one per negotiation"
    );
}

/// Who may counter and when, through the app's own call.
#[tokio::test(flavor = "multi_thread")]
async fn counter_refusals_by_member_and_state() {
    let t = three_members(false).await;
    let offer: Record = t.conductors[0]
        .call(&t.alice.zome("offers"), "create_offer", sample_offer("Web design review", t.service_type.clone(), t.medium.clone()))
        .await;
    let offer = offer.signed_action.hashed.hash.clone();
    t.sync().await;
    let interest: Record = t.conductors[1]
        .call(&t.bob.zome("exchanges"), "create_interest", json!({ "listing": offer, "listing_type": "Offer" }))
        .await;
    let interest = interest.signed_action.hashed.hash.clone();
    t.sync().await;
    let propose = || async {
        let r: Record = t.conductors[0]
            .call(&t.alice.zome("exchanges"), "create_agreement", agreement_input(&offer, &interest, &t.medium))
            .await;
        t.sync().await;
        r.signed_action.hashed.hash.clone()
    };

    // Carol is not accepted: refused before anything else.
    let p = propose().await;
    let pending = t.conductors[2]
        .call_fallible::<_, Record>(&t.carol.zome("exchanges"), "counter_agreement", counter_input(&p, "Flexible"))
        .await;
    assert!(pending.is_err(), "a member who is not accepted cannot counter");

    // Carol accepted now, but she is not a party.
    let carol_user = user_of(&t.conductors[2], &t.carol).await;
    accept_entity(&t.conductors[0], &t.alice, ENTITY_USERS, carol_user).await;
    t.sync().await;
    let third = t.conductors[2]
        .call_fallible::<_, Record>(&t.carol.zome("exchanges"), "counter_agreement", counter_input(&p, "Flexible"))
        .await;
    assert!(third.is_err(), "a member who is not a party cannot counter");

    // After a plain decline.
    let _: Record = t.conductors[1]
        .call(&t.bob.zome("exchanges"), "respond_to_agreement", json!({ "agreement": p, "accepted": false, "note": "No thanks." }))
        .await;
    t.sync().await;
    let after_decline = t.conductors[1]
        .call_fallible::<_, Record>(&t.bob.zome("exchanges"), "counter_agreement", counter_input(&p, "Flexible"))
        .await;
    assert!(after_decline.is_err(), "a declined proposal cannot be countered");

    // After the proposer withdraws.
    let w = propose().await;
    let _: Record = t.conductors[0]
        .call(&t.alice.zome("exchanges"), "cancel_agreement", json!({ "agreement": w, "note": "Withdrawn by the proposer" }))
        .await;
    t.sync().await;
    let after_withdraw = t.conductors[1]
        .call_fallible::<_, Record>(&t.bob.zome("exchanges"), "counter_agreement", counter_input(&w, "Flexible"))
        .await;
    assert!(after_withdraw.is_err(), "a withdrawn proposal cannot be countered");

    // Withdrawing a counter leaves the original declined, not reopened.
    let o = propose().await;
    let c: Record = t.conductors[1]
        .call(&t.bob.zome("exchanges"), "counter_agreement", counter_input(&o, "Flexible"))
        .await;
    let c = c.signed_action.hashed.hash.clone();
    t.sync().await;
    let _: Record = t.conductors[1]
        .call(&t.bob.zome("exchanges"), "cancel_agreement", json!({ "agreement": c, "note": "Withdrawn by the proposer" }))
        .await;
    t.sync().await;
    let original: Exchange = t.conductors[0].call(&t.alice.zome("exchanges"), "get_exchange", o).await;
    assert_eq!(status_of(&original), "Declined");
    let withdrawn: Exchange = t.conductors[0].call(&t.alice.zome("exchanges"), "get_exchange", c).await;
    assert_eq!(status_of(&withdrawn), "Cancelled");
}

/// One live interest per member per listing (#354). A second is refused, one
/// on another listing is not, and after withdrawing a member may show
/// interest again.
#[tokio::test(flavor = "multi_thread")]
async fn one_live_interest_per_listing() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;

    let first: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer_hash, "listing_type": "Offer" }))
        .await;
    let first_hash = first.signed_action.hashed.hash.clone();

    let second = conductors[1]
        .call_fallible::<_, Record>(
            &bob.zome("exchanges"),
            "create_interest",
            json!({ "listing": offer_hash, "listing_type": "Offer" }),
        )
        .await;
    let refusal = format!("{:?}", second.expect_err("a second live interest must be refused"));
    assert!(
        refusal.contains("already shown interest in this listing"),
        "the refusal names the rule: {refusal}"
    );

    // Interest in a different listing is unaffected. That listing names its
    // own service type (#256); a progenitor's lands approved.
    let other_type: Record = conductors[0]
        .call(&alice.zome("service_types"), "create_service_type", sample_service_type("Gardening"))
        .await;
    let other_type = other_type.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let other: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Garden help", other_type, fpf.clone()))
        .await;
    let other_hash = other.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let _: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": other_hash, "listing_type": "Offer" }))
        .await;

    // Withdrawn, then shown again: allowed, and only the new one is live.
    let _: ActionHash = conductors[1]
        .call(&bob.zome("exchanges"), "withdraw_interest", first_hash.clone())
        .await;
    let again: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer_hash, "listing_type": "Offer" }))
        .await;
    assert_ne!(again.signed_action.hashed.hash, first_hash);

    let third = conductors[1]
        .call_fallible::<_, Record>(
            &bob.zome("exchanges"),
            "create_interest",
            json!({ "listing": offer_hash, "listing_type": "Offer" }),
        )
        .await;
    let refusal = format!("{:?}", third.expect_err("the renewed interest is live, so another is refused"));
    assert!(
        refusal.contains("already shown interest in this listing"),
        "the third interest is refused for the rule, not for something else: {refusal}"
    );
}

const DAY_MICROS: i64 = 24 * 60 * 60 * 1_000_000;

/// `agreement_input` with its timeframe replaced.
fn agreement_with_timeframe(listing: &ActionHash, interest: &ActionHash, fpf: &ActionHash, timeframe: Value) -> Value {
    let mut input = agreement_input(listing, interest, fpf);
    input["delivery_timeframe"] = timeframe;
    input
}

/// An agreement's window is checked against the writing action's own timestamp
/// (#380): a proposal with a past end is refused; a counter is a new agreement,
/// so its window is checked when the counter is written; a counter changing only
/// the window, to a later one, is accepted.
#[tokio::test(flavor = "multi_thread")]
async fn an_agreement_window_is_checked_when_written_and_when_countered() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;
    let interest: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer_hash, "listing_type": "Offer" }))
        .await;
    let interest_hash = interest.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let now = Timestamp::now().as_micros();
    let past = json!({ "Dates": { "start": null, "end": now - DAY_MICROS } });
    let result = conductors[1]
        .call_fallible::<_, Record>(
            &bob.zome("exchanges"),
            "create_agreement",
            agreement_with_timeframe(&offer_hash, &interest_hash, &fpf, past.clone()),
        )
        .await
        .map_err(|e| format!("{e:?}"));
    assert!(
        matches!(&result, Err(e) if e.contains("must end after the moment it is written")),
        "a proposal with a past end must be refused: {result:?}"
    );

    let window = json!({ "Dates": { "start": now + DAY_MICROS, "end": now + 10 * DAY_MICROS } });
    let proposal: Record = conductors[1]
        .call(
            &bob.zome("exchanges"),
            "create_agreement",
            agreement_with_timeframe(&offer_hash, &interest_hash, &fpf, window),
        )
        .await;
    let proposal_hash = proposal.signed_action.hashed.hash.clone();
    assert_eq!(
        agreement_view(&proposal).delivery_timeframe,
        Timeframe::Dates { start: Some(now + DAY_MICROS), end: now + 10 * DAY_MICROS }
    );
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Alice counters with a past window: refused against the counter's own timestamp.
    let result = conductors[0]
        .call_fallible::<_, Record>(
            &alice.zome("exchanges"),
            "counter_agreement",
            json!({
                "agreement": proposal_hash,
                "primary_quantity": { "value": "2", "unit": "h" },
                "reciprocal_quantity": null,
                "delivery_timeframe": past
            }),
        )
        .await
        .map_err(|e| format!("{e:?}"));
    assert!(
        matches!(&result, Err(e) if e.contains("must end after the moment it is written")),
        "a counter with a past end must be refused: {result:?}"
    );

    // A counter changing only the window, to a later one: accepted.
    let later = json!({ "Dates": { "start": null, "end": now + 20 * DAY_MICROS } });
    let counter: Record = conductors[0]
        .call(
            &alice.zome("exchanges"),
            "counter_agreement",
            json!({
                "agreement": proposal_hash,
                "primary_quantity": { "value": "2", "unit": "h" },
                "reciprocal_quantity": null,
                "delivery_timeframe": later
            }),
        )
        .await;
    assert_eq!(
        agreement_view(&counter).delivery_timeframe,
        Timeframe::Dates { start: None, end: now + 20 * DAY_MICROS }
    );
}

/// The old free-text timeframe no longer reads (alpha 2 resets the network, so
/// nothing old needs reading): that is the point of the typed field.
#[tokio::test(flavor = "multi_thread")]
async fn a_free_text_timeframe_does_not_deserialise() {
    let (conductors, alice, bob, offer_hash, fpf) = setup_with_offer().await;
    let interest: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer_hash, "listing_type": "Offer" }))
        .await;
    let interest_hash = interest.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let result = conductors[1]
        .call_fallible::<_, Record>(
            &bob.zome("exchanges"),
            "create_agreement",
            agreement_with_timeframe(&offer_hash, &interest_hash, &fpf, json!("Within 2 weeks")),
        )
        .await
        .map_err(|e| format!("{e:?}"));
    assert!(
        matches!(&result, Err(e) if e.to_lowercase().contains("deserializ")),
        "free text must fail to deserialise: {result:?}"
    );
}

/// The parts of an `Agreement` entry the pairing test reads.
#[derive(Debug, Serialize, Deserialize)]
struct PairView {
    medium: String,
    reciprocal: TermView,
}
holochain_serialized_bytes::holochain_serial!(PairView);

#[derive(Debug, Serialize, Deserialize)]
struct TermView {
    resource_conforms_to: String,
    resource_kind: String,
}

/// **A Service Exchange pairs a request with the giver's own offer** (Sam, 20 December).
///
/// Bob requests garden help naming Service Exchange; Alice provides, and the return is
/// one of Bob's offers. Tests that only ever named Free/Pay it Forward never wrote this
/// pair, which is how it was missed before. The pair is checked end to end: both
/// listings written with real mediums, the giver's offer found where the propose page
/// looks for it, and the agreement proposed, accepted and completed on it.
///
/// Bob's offer also names a medium he suggested and Alice approved. Approval writes a
/// revision, and the create form picks from the approved list, so the offer is given the
/// revision hash: the listing must still hold the root.
#[tokio::test(flavor = "multi_thread")]
async fn a_service_exchange_pairs_a_request_with_the_givers_offer() {
    let t = three_members(true).await;
    let (alice_c, bob_c) = (&t.conductors[0], &t.conductors[1]);
    let service_exchange = a_medium(alice_c, &t.alice, "EXCHANGE_SERVICES", "Service Exchange").await;
    let seeds: Record = bob_c
        .call(&t.bob.zome("mediums_of_exchange"), "suggest_medium_of_exchange", sample_medium_of_exchange("SEEDS", "Seeds"))
        .await;
    let seeds = seeds.signed_action.hashed.hash.clone();
    t.sync().await;
    let _: () = alice_c
        .call(&t.alice.zome("mediums_of_exchange"), "approve_medium_of_exchange", seeds.clone())
        .await;
    t.sync().await;
    let approved: Vec<Record> = bob_c
        .call(&t.bob.zome("mediums_of_exchange"), "get_approved_mediums_of_exchange", ())
        .await;
    let seeds_revision = approved
        .iter()
        .find(|r| r.entry().to_app_option::<MediumOfExchange>().ok().flatten().is_some_and(|m| m.name == "Seeds"))
        .expect("Seeds is approved")
        .action_address()
        .clone();
    assert_ne!(seeds_revision, seeds, "approval writes a revision, so the list carries a hash other than the root");

    // Bob's offer, the return side, names Service Exchange and Seeds by its revision.
    let mut offer = sample_offer("Dog walking", t.service_type.clone(), service_exchange.clone());
    offer.medium_of_exchange_hashes.push(seeds_revision);
    let offer: Record = bob_c.call(&t.bob.zome("offers"), "create_offer", offer).await;
    let written: Offer = offer.entry().to_app_option().unwrap().expect("an offer");
    assert_eq!(
        written.medium_of_exchange_hashes,
        vec![service_exchange.clone(), seeds.clone()],
        "the offer holds each medium's root, whatever revision it was given"
    );
    assert_eq!(written.medium_of_exchange_approvals.len(), 2, "with an approval for each");

    // Bob's request, the listing the exchange is on, names Service Exchange too.
    let request: Record = bob_c
        .call(&t.bob.zome("requests"), "create_request", sample_request("Garden help", t.service_type.clone(), service_exchange.clone()))
        .await;
    let request = request.signed_action.hashed.hash.clone();
    t.sync().await;

    // The propose page finds the giver's offers here; Bob gives the return.
    let bob_user = user_of(bob_c, &t.bob).await;
    let givers: Vec<Record> = alice_c
        .call(&t.alice.zome("offers"), "get_user_active_offers", bob_user)
        .await;
    assert!(
        givers.iter().any(|r| r.action_address() == offer.action_address()),
        "Bob's offer is among the offers the proposer can name"
    );

    // Alice shows interest and proposes: she provides, Bob returns dog walking.
    let interest: Record = alice_c
        .call(&t.alice.zome("exchanges"), "create_interest", json!({ "listing": request, "listing_type": "Request" }))
        .await;
    let interest = interest.signed_action.hashed.hash.clone();
    t.sync().await;
    let proposal: Record = alice_c
        .call(
            &t.alice.zome("exchanges"),
            "create_agreement",
            json!({
                "listing": request,
                "listing_type": "Request",
                "interest": interest,
                "primary": service_term("Provide", "Gardening"),
                "reciprocal": { "direction": "Receive", "resource_conforms_to": "Dog walking", "resource_kind": "Service", "quantity": null },
                "medium": "Service Exchange",
                "medium_hash": service_exchange,
                "reciprocal_offer": offer.action_address(),
                "terms": "",
                "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
            }),
        )
        .await;
    let proposal = proposal.signed_action.hashed.hash.clone();
    t.sync().await;

    let _: Record = bob_c
        .call(&t.bob.zome("exchanges"), "respond_to_agreement", json!({ "agreement": proposal, "accepted": true, "note": "" }))
        .await;
    t.sync().await;
    for (i, cell) in [(0usize, &t.alice), (1usize, &t.bob)] {
        let _: Record = t.conductors[i].call(&cell.zome("exchanges"), "complete_agreement", proposal.clone()).await;
    }
    t.sync().await;

    let ex: Exchange = bob_c.call(&t.bob.zome("exchanges"), "get_exchange", proposal.clone()).await;
    assert_eq!(status_of(&ex), "Complete");
    let pair: PairView = ex.agreement.entry().to_app_option().unwrap().expect("an agreement");
    assert_eq!(pair.medium, "Service Exchange");
    assert_eq!(pair.reciprocal.resource_kind, "Service");
    assert_eq!(pair.reciprocal.resource_conforms_to, "Dog walking", "the return names the giver's offer");
}

// ---------------------------------------------------------------------------
// The terms a proposal was made against (#687 review, points 3 and 4)
// ---------------------------------------------------------------------------

/// The revisions an agreement relies on.
#[derive(Debug, Serialize, Deserialize)]
struct RevisionsView {
    medium: String,
    #[serde(default)]
    medium_revision: Option<ActionHash>,
    #[serde(default)]
    reciprocal_offer_revision: Option<ActionHash>,
    #[serde(default)]
    listing_revision: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(RevisionsView);

fn revisions_of(record: &Record) -> RevisionsView {
    record.entry().to_app_option().unwrap().expect("an agreement")
}

fn failure<T: std::fmt::Debug, E: std::fmt::Debug>(outcome: Result<T, E>) -> String {
    match outcome {
        Ok(value) => panic!("expected a refusal, got {value:?}"),
        Err(e) => format!("{e:?}"),
    }
}

/// A currency agreement on `listing`, paid in the medium as `name` reads it.
fn paid_in(listing: &ActionHash, listing_type: &str, interest: &ActionHash, currency: &ActionHash, name: &str) -> Value {
    json!({
        "listing": listing,
        "listing_type": listing_type,
        "interest": interest,
        "primary": service_term("Provide", "Gardening"),
        "reciprocal": {
            "direction": "Receive",
            "resource_conforms_to": name,
            "resource_kind": "Currency",
            "quantity": { "value": "2", "unit": name }
        },
        "medium": name,
        "medium_hash": currency,
        "terms": "",
        "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
    })
}

/// **A medium's label is its name, as its latest revision reads** (point 4). Alice
/// renames Time bank hours to Community hours. A proposal still showing the old name is
/// refused, as a page loaded before the rename would send it; one showing the new name
/// is written, naming the revision its label comes from, and validation checks that
/// revision's name.
///
/// **To make it go red:** drop the label check from `create_agreement` (the old name is
/// then refused by validation, with its own text), or record no `medium_revision` (the
/// new name then fails validation against the original's).
#[tokio::test(flavor = "multi_thread")]
async fn a_renamed_medium_is_proposed_under_its_new_name() {
    let t = three_members(true).await;
    let request: Record = t.conductors[0]
        .call(&t.alice.zome("requests"), "create_request", sample_request("Garden help", t.service_type.clone(), t.currency.clone()))
        .await;
    let request = request.action_address().clone();
    t.sync().await;
    let interest: Record = t.conductors[1]
        .call(&t.bob.zome("exchanges"), "create_interest", json!({ "listing": request, "listing_type": "Request" }))
        .await;
    let interest = interest.action_address().clone();

    let latest: Option<Record> = t.conductors[0]
        .call(&t.alice.zome("mediums_of_exchange"), "get_latest_medium_of_exchange_record", t.currency.clone())
        .await;
    let mut renamed = sample_medium_of_exchange("TBH", "Community hours").medium_of_exchange;
    renamed.exchange_type = "currency".to_string();
    let _: Record = t.conductors[0]
        .call(
            &t.alice.zome("mediums_of_exchange"),
            "update_medium_of_exchange",
            json!({
                "original_action_hash": t.currency,
                "previous_action_hash": latest.expect("the medium").action_address(),
                "updated_medium_of_exchange": renamed,
            }),
        )
        .await;
    t.sync().await;

    let stale = failure(
        t.conductors[0]
            .call_fallible::<_, Record>(&t.alice.zome("exchanges"), "create_agreement", paid_in(&request, "Request", &interest, &t.currency, "Time bank hours"))
            .await,
    );
    assert!(stale.contains("renamed since the page loaded"), "the old name is refused: {stale}");

    let proposal: Record = t.conductors[0]
        .call(&t.alice.zome("exchanges"), "create_agreement", paid_in(&request, "Request", &interest, &t.currency, "Community hours"))
        .await;
    let written = revisions_of(&proposal);
    assert_eq!(written.medium, "Community hours");
    assert!(written.medium_revision.is_some(), "the agreement names the revision its label comes from");
}

/// **A listing changed after a proposal needs the proposal made again** (Sam, 31
/// December). Alice proposes on her offer; she then edits the offer. Bob cannot accept
/// the proposal, which was made against the offer as it read before, nor counter it,
/// and it reads as revised; he can still decline it. A proposal made after the edit
/// names the new revision and is accepted.
///
/// **To make it go red:** drop `refuse_if_terms_moved` from `respond_to_agreement`.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_is_accepted_only_on_the_listing_it_was_made_against() {
    let t = three_members(true).await;
    let offer: Record = t.conductors[0]
        .call(&t.alice.zome("offers"), "create_offer", sample_offer("Web design review", t.service_type.clone(), t.medium.clone()))
        .await;
    let offer = offer.action_address().clone();
    t.sync().await;
    let interest: Record = t.conductors[1]
        .call(&t.bob.zome("exchanges"), "create_interest", json!({ "listing": offer, "listing_type": "Offer" }))
        .await;
    let interest = interest.action_address().clone();
    t.sync().await;
    let before: Record = t.conductors[0]
        .call(&t.alice.zome("exchanges"), "create_agreement", agreement_input(&offer, &interest, &t.medium))
        .await;
    assert_eq!(revisions_of(&before).listing_revision, None, "made against the original");
    let declined: Record = t.conductors[0]
        .call(&t.alice.zome("exchanges"), "create_agreement", agreement_input(&offer, &interest, &t.medium))
        .await;
    t.sync().await;

    let edited: Record = t.conductors[0]
        .call(
            &t.alice.zome("offers"),
            "update_offer",
            json!({
                "original_action_hash": offer,
                "previous_action_hash": offer,
                "updated_offer": sample_offer("Web design review, two sessions", t.service_type.clone(), t.medium.clone()).offer,
                "service_type_hash": t.service_type,
                "medium_of_exchange_hashes": [t.medium],
            }),
        )
        .await;
    t.sync().await;

    let yes = failure(
        t.conductors[1]
            .call_fallible::<_, Record>(
                &t.bob.zome("exchanges"),
                "respond_to_agreement",
                json!({ "agreement": before.action_address(), "accepted": true, "note": "" }),
            )
            .await,
    );
    assert!(yes.contains("The listing has changed since this proposal was made"), "acceptance refused: {yes}");
    let shown: Exchange = t.conductors[1].call(&t.bob.zome("exchanges"), "get_exchange", before.action_address().clone()).await;
    assert!(shown.revised, "the open proposal reads as revised");
    let countered = failure(
        t.conductors[1]
            .call_fallible::<_, Record>(
                &t.bob.zome("exchanges"),
                "counter_agreement",
                json!({
                    "agreement": before.action_address(),
                    "primary_quantity": null,
                    "reciprocal_quantity": null,
                    "delivery_timeframe": { "Preset": "Flexible" }
                }),
            )
            .await,
    );
    assert!(countered.contains("The listing has changed since this proposal was made"), "a counter is refused too: {countered}");
    let _: Record = t.conductors[1]
        .call(
            &t.bob.zome("exchanges"),
            "respond_to_agreement",
            json!({ "agreement": declined.action_address(), "accepted": false, "note": "Not on the new terms" }),
        )
        .await;

    let after: Record = t.conductors[0]
        .call(&t.alice.zome("exchanges"), "create_agreement", agreement_input(&offer, &interest, &t.medium))
        .await;
    assert_eq!(revisions_of(&after).listing_revision.as_ref(), Some(edited.action_address()), "made against the edit");
    t.sync().await;
    let _: Record = t.conductors[1]
        .call(
            &t.bob.zome("exchanges"),
            "respond_to_agreement",
            json!({ "agreement": after.action_address(), "accepted": true, "note": "" }),
        )
        .await;
}

/// **A service return names its offer as it reads now** (point 3). Bob retitles the
/// offer Alice named as his return. Her proposal made before cannot be accepted; a
/// proposal still naming the old title is refused; one naming the new title is written,
/// with the revision its title comes from, and accepted. Before, validation compared
/// the original title, so a retitled offer could never be named again.
///
/// **To make it go red:** record no `reciprocal_offer_revision` in `create_agreement`
/// (the new title fails validation), or drop the return check from
/// `refuse_if_terms_moved` (the old proposal is accepted).
#[tokio::test(flavor = "multi_thread")]
async fn a_retitled_return_offer_is_named_by_its_new_title() {
    let t = three_members(true).await;
    let (alice_c, bob_c) = (&t.conductors[0], &t.conductors[1]);
    let service_exchange = a_medium(alice_c, &t.alice, "EXCHANGE_SERVICES", "Service Exchange").await;
    // Bob's conductor must see the medium, and its approval, before his offer names it.
    t.sync().await;
    let offer: Record = bob_c
        .call(&t.bob.zome("offers"), "create_offer", sample_offer("Dog walking", t.service_type.clone(), service_exchange.clone()))
        .await;
    let offer = offer.action_address().clone();
    let request: Record = bob_c
        .call(&t.bob.zome("requests"), "create_request", sample_request("Garden help", t.service_type.clone(), service_exchange.clone()))
        .await;
    let request = request.action_address().clone();
    t.sync().await;
    let interest: Record = alice_c
        .call(&t.alice.zome("exchanges"), "create_interest", json!({ "listing": request, "listing_type": "Request" }))
        .await;
    let interest = interest.action_address().clone();
    t.sync().await;
    let returning = |title: &str| {
        json!({
            "listing": request,
            "listing_type": "Request",
            "interest": interest,
            "primary": service_term("Provide", "Gardening"),
            "reciprocal": { "direction": "Receive", "resource_conforms_to": title, "resource_kind": "Service", "quantity": null },
            "medium": "Service Exchange",
            "medium_hash": service_exchange,
            "reciprocal_offer": offer,
            "terms": "",
            "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
        })
    };
    let before: Record = alice_c.call(&t.alice.zome("exchanges"), "create_agreement", returning("Dog walking")).await;
    t.sync().await;

    let retitled: Record = bob_c
        .call(
            &t.bob.zome("offers"),
            "update_offer",
            json!({
                "original_action_hash": offer,
                "previous_action_hash": offer,
                "updated_offer": sample_offer("Dog walking and sitting", t.service_type.clone(), service_exchange.clone()).offer,
                "service_type_hash": t.service_type,
                "medium_of_exchange_hashes": [service_exchange],
            }),
        )
        .await;
    t.sync().await;

    let yes = failure(
        bob_c
            .call_fallible::<_, Record>(
                &t.bob.zome("exchanges"),
                "respond_to_agreement",
                json!({ "agreement": before.action_address(), "accepted": true, "note": "" }),
            )
            .await,
    );
    assert!(yes.contains("The offer named as the return has changed"), "acceptance refused: {yes}");
    let stale = failure(
        alice_c
            .call_fallible::<_, Record>(&t.alice.zome("exchanges"), "create_agreement", returning("Dog walking"))
            .await,
    );
    assert!(stale.contains("has changed since the page loaded"), "the old title is refused: {stale}");

    let after: Record = alice_c
        .call(&t.alice.zome("exchanges"), "create_agreement", returning("Dog walking and sitting"))
        .await;
    assert_eq!(
        revisions_of(&after).reciprocal_offer_revision.as_ref(),
        Some(retitled.action_address()),
        "the return names the revision its title comes from"
    );
    t.sync().await;
    let _: Record = bob_c
        .call(&t.bob.zome("exchanges"), "respond_to_agreement", json!({ "agreement": after.action_address(), "accepted": true, "note": "" }))
        .await;
}

// ---------------------------------------------------------------------------
// A retired service type or medium (#687 review, point 2)
// ---------------------------------------------------------------------------

/// A retired item and the active listings that still name it.
#[derive(Debug, Serialize, Deserialize)]
struct RetiredView {
    item: ActionHash,
    retired_at: Timestamp,
    offers: Vec<ActionHash>,
    requests: Vec<ActionHash>,
}

fn edit_of(listing: &ActionHash, kind: &str, title: &str, service_type: &ActionHash, medium: &ActionHash) -> Value {
    let (field, entry) = if kind == "offer" {
        ("updated_offer", serde_json::to_value(sample_offer(title, service_type.clone(), medium.clone()).offer).unwrap())
    } else {
        ("updated_request", serde_json::to_value(sample_request(title, service_type.clone(), medium.clone()).request).unwrap())
    };
    json!({
        "original_action_hash": listing,
        "previous_action_hash": listing,
        field: entry,
        "service_type_hash": service_type,
        "medium_of_exchange_hashes": [medium],
    })
}

/// **A retired service type or medium takes no new proposals, its listings can still be
/// edited, and administrators get a list of them** (Sam, 31 December).
///
/// Alice retires Time bank hours, which her request names: a new proposal in it is
/// refused, she can still edit the request, and it is listed under the retired medium;
/// once archived it is not. She then retires Gardening, which her offer names: Bob
/// cannot counter the proposal he was sent, a new proposal is refused, the offer can
/// still be edited, and it is listed under the retired service type.
///
/// **To make it go red:** drop `refuse_if_retired` from `create_agreement` or
/// `counter_agreement`; check approval again for an item the listing already names in
/// `update_service_type_links` or `update_medium_of_exchange_links` (the edits fail, as
/// in Sacha's review); or leave a listing out of the retired lists.
#[tokio::test(flavor = "multi_thread")]
async fn a_retired_service_type_or_medium_takes_no_new_proposals() {
    let t = three_members(true).await;
    let (alice_c, bob_c) = (&t.conductors[0], &t.conductors[1]);

    // The medium first, while Gardening is approved.
    let request: Record = alice_c
        .call(&t.alice.zome("requests"), "create_request", sample_request("Garden help", t.service_type.clone(), t.currency.clone()))
        .await;
    let request = request.action_address().clone();
    t.sync().await;
    let interest: Record = bob_c
        .call(&t.bob.zome("exchanges"), "create_interest", json!({ "listing": request, "listing_type": "Request" }))
        .await;
    let interest = interest.action_address().clone();
    t.sync().await;
    let _: () = alice_c.call(&t.alice.zome("mediums_of_exchange"), "delete_medium_of_exchange", t.currency.clone()).await;
    t.sync().await;

    let in_retired = failure(
        alice_c
            .call_fallible::<_, Record>(&t.alice.zome("exchanges"), "create_agreement", currency_agreement(&request, "Request", &interest, &t.currency))
            .await,
    );
    assert!(in_retired.contains("This medium of exchange has been retired"), "a proposal in a retired medium: {in_retired}");
    let _: Record = alice_c
        .call(&t.alice.zome("requests"), "update_request", edit_of(&request, "request", "Garden help, edited", &t.service_type, &t.currency))
        .await;
    t.sync().await;
    let by_medium: Vec<RetiredView> = bob_c
        .call(&t.bob.zome("mediums_of_exchange"), "get_listings_naming_retired_mediums_of_exchange", ())
        .await;
    let entry = by_medium.iter().find(|r| r.item == t.currency).expect("Time bank hours is listed as retired");
    assert_eq!(entry.requests, vec![request.clone()], "with the request that names it, by its original");
    let _: bool = alice_c.call(&t.alice.zome("requests"), "archive_request", request.clone()).await;
    t.sync().await;
    let by_medium: Vec<RetiredView> = bob_c
        .call(&t.bob.zome("mediums_of_exchange"), "get_listings_naming_retired_mediums_of_exchange", ())
        .await;
    assert!(by_medium.iter().all(|r| r.item != t.currency), "an archived listing leaves the list");

    // Then the service type.
    let offer: Record = alice_c
        .call(&t.alice.zome("offers"), "create_offer", sample_offer("Web design review", t.service_type.clone(), t.medium.clone()))
        .await;
    let offer = offer.action_address().clone();
    t.sync().await;
    let interest: Record = bob_c
        .call(&t.bob.zome("exchanges"), "create_interest", json!({ "listing": offer, "listing_type": "Offer" }))
        .await;
    let interest = interest.action_address().clone();
    t.sync().await;
    let proposal: Record = alice_c
        .call(&t.alice.zome("exchanges"), "create_agreement", agreement_input(&offer, &interest, &t.medium))
        .await;
    t.sync().await;
    let _: ActionHash = alice_c.call(&t.alice.zome("service_types"), "delete_service_type", t.service_type.clone()).await;
    t.sync().await;

    let countered = failure(
        bob_c
            .call_fallible::<_, Record>(
                &t.bob.zome("exchanges"),
                "counter_agreement",
                json!({
                    "agreement": proposal.action_address(),
                    "primary_quantity": null,
                    "reciprocal_quantity": null,
                    "delivery_timeframe": { "Preset": "Flexible" }
                }),
            )
            .await,
    );
    assert!(countered.contains("service type has been retired"), "a counter on a retired service type: {countered}");
    let fresh = failure(
        alice_c
            .call_fallible::<_, Record>(&t.alice.zome("exchanges"), "create_agreement", agreement_input(&offer, &interest, &t.medium))
            .await,
    );
    assert!(fresh.contains("service type has been retired"), "a new proposal on a retired service type: {fresh}");
    let _: Record = alice_c
        .call(&t.alice.zome("offers"), "update_offer", edit_of(&offer, "offer", "Web design review, edited", &t.service_type, &t.medium))
        .await;
    t.sync().await;
    let by_type: Vec<RetiredView> = bob_c
        .call(&t.bob.zome("service_types"), "get_listings_naming_retired_service_types", ())
        .await;
    let entry = by_type.iter().find(|r| r.item == t.service_type).expect("Gardening is listed as retired");
    assert_eq!(entry.offers, vec![offer.clone()], "with the active offer that names it");
    assert!(entry.requests.is_empty(), "and not the archived request");
}
