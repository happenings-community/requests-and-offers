//! Trying to break the exchange record's integrity rules (#333).
//!
//! The real coordinator only ever writes valid counters, so these tests use the
//! test-only `exchanges_probe` zome (tests/zomes/exchanges_probe) to hand the
//! integrity zome raw entries and links. Every forged write must be rejected by
//! validation, and each test checks the rejection names the rule it broke, so a
//! test cannot pass because something else failed. Each group ends with a valid
//! write through the same probe, which shows the probe itself works.
//!
//! A refused write is all-or-nothing: nothing from the zome call is kept, so one
//! open proposal can take many attempts in a row.

use holochain::prelude::*;
use holochain::sweettest::*;
use requests_and_offers_sweettest::common::*;
use serde_json::json;

// ---------------------------------------------------------------------------
// Mirrors of the exchanges integrity types, so entries can be read, altered and
// sent back through the probe.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Quantity {
    value: String,
    unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct ExchangeTerm {
    direction: String,
    resource_conforms_to: String,
    resource_kind: String,
    quantity: Option<Quantity>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Countering {
    agreement: ActionHash,
    decline: ActionHash,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Agreement {
    listing: ActionHash,
    listing_type: String,
    interest: ActionHash,
    counterparty: ActionHash,
    provider: ActionHash,
    receiver: ActionHash,
    primary: ExchangeTerm,
    reciprocal: ExchangeTerm,
    medium: String,
    /// The medium, by its root hash, which the listing names (#234).
    medium_hash: ActionHash,
    /// Under Service Exchange, the giver's offer the return is.
    reciprocal_offer: Option<ActionHash>,
    /// The revisions the agreement relies on (#687 review, points 3 and 4).
    #[serde(default)]
    medium_revision: Option<ActionHash>,
    #[serde(default)]
    reciprocal_offer_revision: Option<ActionHash>,
    #[serde(default)]
    listing_revision: Option<ActionHash>,
    terms: String,
    delivery_timeframe: Timeframe,
    counters: Option<Countering>,
    /// The member grant the write rests on (the grants stack, #378).
    grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(Agreement);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Response {
    agreement: ActionHash,
    accepted: bool,
    note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Interest {
    listing: ActionHash,
    listing_type: String,
    user: ActionHash,
    /// The member grant the interest rests on (the grants stack, #378).
    grant: Option<ActionHash>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ProbeDeclineThenCounter {
    decline: Response,
    counter: Agreement,
    gap: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct ProbeDeclineThenCounterOutput {
    decline: ActionHash,
    counter: ActionHash,
}

#[derive(Debug, Serialize, Deserialize)]
struct ProbeLink {
    base: ActionHash,
    target: ActionHash,
}

// ---------------------------------------------------------------------------
// Setup
// ---------------------------------------------------------------------------

/// Alice (progenitor, admin) offers; Bob and Carol are accepted members. Bob
/// registers interest and Alice proposes to him, so Bob is the counterparty.
struct World {
    conductors: SweetConductorBatch,
    alice: SweetCell,
    bob: SweetCell,
    carol: SweetCell,
    /// The approved service type every offer here names (a listing names one since #256).
    service_type: ActionHash,
    medium: ActionHash,
    /// "Time bank hours", a currency the shared offer names beside Free/Pay it Forward,
    /// which the proposals here are paid in (#234).
    currency: ActionHash,
    /// Service Exchange, the shared offer's third medium.
    service_exchange: ActionHash,
    /// "Pounds", a second currency the shared offer names, so a counter can move to
    /// another medium the listing allows with a return that fits it, and only the
    /// counter rule is left to refuse it.
    pounds: ActionHash,
    offer: ActionHash,
    interest: ActionHash,
    /// Each member's grant, which a write through the probe must carry: an
    /// agreement is a role act (#378) before it is anything else.
    alice_grant: ActionHash,
    bob_grant: ActionHash,
    carol_grant: ActionHash,
}

impl World {
    async fn sync(&self) {
        await_consistency_s(30, [&self.alice, &self.bob, &self.carol])
            .await
            .unwrap();
    }

    /// Alice proposes to Bob on the shared offer; returns the proposal's hash
    /// and its entry.
    async fn propose(&self) -> (ActionHash, Agreement) {
        let record: Record = self.conductors[0]
            .call(
                &self.alice.zome("exchanges"),
                "create_agreement",
                json!({
                    "listing": self.offer,
                    "listing_type": "Offer",
                    "interest": self.interest,
                    "primary": {
                        "direction": "Provide",
                        "resource_conforms_to": "Web design",
                        "resource_kind": "Service",
                        "quantity": { "value": "2", "unit": "h" }
                    },
                    "reciprocal": {
                        "direction": "Receive",
                        "resource_conforms_to": "Time bank hours",
                        "resource_kind": "Currency",
                        "quantity": { "value": "2", "unit": "Time bank hours" }
                    },
                    "medium": "Time bank hours",
                    "medium_hash": self.currency,
                    "terms": "Two hours over a call.",
                    "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
                }),
            )
            .await;
        self.sync().await;
        let entry: Agreement = record.entry().to_app_option().unwrap().expect("agreement");
        (record.signed_action.hashed.hash.clone(), entry)
    }

    /// Bob's probe: a decline of `countered` followed by `counter`.
    async fn bob_decline_then_counter(
        &self,
        countered: &ActionHash,
        counter: Agreement,
        gap: bool,
    ) -> Result<ProbeDeclineThenCounterOutput, String> {
        self.conductors[1]
            .call_fallible::<_, ProbeDeclineThenCounterOutput>(
                &self.bob.zome("exchanges_probe"),
                "probe_decline_then_counter",
                ProbeDeclineThenCounter {
                    decline: decline_of(countered),
                    counter,
                    gap,
                },
            )
            .await
            .map_err(|e| format!("{e:?}"))
    }
}

async fn member_hash(conductor: &SweetConductor, cell: &SweetCell) -> ActionHash {
    let links: Vec<Link> = conductor
        .call(&cell.zome("users_organizations"), "get_agent_user", cell.agent_pubkey().clone())
        .await;
    links[0].target.clone().into_action_hash().unwrap()
}

/// The agent's live member grant, as issued on acceptance.
async fn member_grant(conductor: &SweetConductor, cell: &SweetCell) -> ActionHash {
    let records: Vec<Record> = conductor
        .call(&cell.zome("administration"), "get_agent_grants", cell.agent_pubkey().clone())
        .await;
    records
        .into_iter()
        .find(|r| {
            let grant: RoleGrant = r.entry().to_app_option().unwrap().expect("a grant entry");
            grant.role == "member"
        })
        .expect("an accepted member holds a member grant")
        .action_address()
        .clone()
}

async fn world() -> World {
    let (conductors, mut cells) = setup_agents_with_alice_as_progenitor(3, true).await;
    let carol = cells.pop().unwrap();
    let bob = cells.pop().unwrap();
    let alice = cells.pop().unwrap();

    for (i, (cell, name)) in [(&alice, "Alice"), (&bob, "Bob"), (&carol, "Carol")]
        .into_iter()
        .enumerate()
    {
        conductors[i]
            .call::<_, Record>(&cell.zome("users_organizations"), "create_user", sample_user(name))
            .await;
    }
    await_consistency_s(30, [&alice, &bob, &carol]).await.unwrap();
    for (i, cell) in [&alice, &bob, &carol].into_iter().enumerate().skip(1) {
        let user = member_hash(&conductors[i], cell).await;
        accept_entity(&conductors[0], &alice, ENTITY_USERS, user).await;
    }
    await_consistency_s(30, [&alice, &bob, &carol]).await.unwrap();

    // A listing names one service type; a progenitor's lands approved.
    let service_type: Record = conductors[0]
        .call(
            &alice.zome("service_types"),
            "create_service_type",
            sample_service_type("Web Design Review"),
        )
        .await;
    let service_type = service_type.signed_action.hashed.hash.clone();
    let fpf = a_medium(&conductors[0], &alice, "PIF", "Free/Pay it Forward").await;
    let currency = a_currency(&conductors[0], &alice, "TBH", "Time bank hours").await;
    let service_exchange = a_medium(&conductors[0], &alice, "EXCHANGE_SERVICES", "Service Exchange").await;
    let pounds = a_currency(&conductors[0], &alice, "GBP", "Pounds").await;
    await_consistency_s(30, [&alice, &bob, &carol]).await.unwrap();

    let mut offer = sample_offer("Web design review", service_type.clone(), fpf.clone());
    offer.medium_of_exchange_hashes.push(currency.clone());
    offer.medium_of_exchange_hashes.push(service_exchange.clone());
    offer.medium_of_exchange_hashes.push(pounds.clone());
    let offer: Record = conductors[0].call(&alice.zome("offers"), "create_offer", offer).await;
    let offer = offer.signed_action.hashed.hash.clone();
    await_consistency_s(30, [&alice, &bob, &carol]).await.unwrap();

    let interest: Record = conductors[1]
        .call(&bob.zome("exchanges"), "create_interest", json!({ "listing": offer, "listing_type": "Offer" }))
        .await;
    let interest = interest.signed_action.hashed.hash.clone();
    await_consistency_s(30, [&alice, &bob, &carol]).await.unwrap();

    let alice_grant = member_grant(&conductors[0], &alice).await;
    let bob_grant = member_grant(&conductors[1], &bob).await;
    let carol_grant = member_grant(&conductors[2], &carol).await;

    World { conductors, alice, bob, carol, service_type, medium: fpf, currency, service_exchange, pounds, offer, interest, alice_grant, bob_grant, carol_grant }
}

/// A valid counter of `proposal`: the same terms with a new timeframe, naming
/// the proposal. The probe fills in the decline.
/// A counter of `countered`, written by the member holding `grant`.
fn counter_of(countered: &ActionHash, proposal: &Agreement, grant: &ActionHash) -> Agreement {
    let mut counter = proposal.clone();
    counter.grant = Some(grant.clone());
    // The proposal's author becomes the counterparty of the counter.
    counter.counterparty = if proposal.counterparty == proposal.provider {
        proposal.receiver.clone()
    } else {
        proposal.provider.clone()
    };
    counter.delivery_timeframe = Timeframe::Preset(TimeframePreset::Flexible);
    counter.counters = Some(Countering {
        agreement: countered.clone(),
        decline: countered.clone(), // replaced by the probe
    });
    counter
}

fn decline_of(agreement: &ActionHash) -> Response {
    Response {
        agreement: agreement.clone(),
        accepted: false,
        note: "Countered with a new proposal".into(),
    }
}

/// Asserts a probe write was refused, and that the refusal names `reason`.
fn refused<T: std::fmt::Debug>(result: Result<T, String>, reason: &str, what: &str) {
    match result {
        Ok(v) => panic!("{what}: expected a refusal naming \"{reason}\", but it was accepted: {v:?}"),
        Err(e) => assert!(
            e.contains(reason),
            "{what}: refused, but not for \"{reason}\". The error was: {e}"
        ),
    }
}

// ---------------------------------------------------------------------------
// The probe never ships
// ---------------------------------------------------------------------------

/// The packed DNA has no test-only zome. If this fails, a probe has been added
/// to dna.yaml and would ship to members.
#[tokio::test(flavor = "multi_thread")]
async fn the_shipped_dna_contains_no_probe() {
    let dna = SweetDnaFile::from_bundle(std::path::Path::new(DNA_PATH))
        .await
        .expect("DNA bundle");
    let names: Vec<String> = dna
        .dna_def()
        .coordinator_zomes
        .iter()
        .map(|(name, _)| name.to_string())
        .collect();
    assert!(names.iter().any(|n| n == "exchanges"), "sanity: the real zome is there");
    assert!(
        !names.iter().any(|n| n.contains("probe")),
        "a test-only zome is packed into the shipped DNA: {names:?}"
    );
}

// ---------------------------------------------------------------------------
// Who may counter
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn only_the_recipient_may_counter() {
    let w = world().await;
    let (p, proposal) = w.propose().await;

    // Alice wrote the proposal: her decline of it is itself invalid, so the
    // whole write is refused.
    let alice = w.conductors[0]
        .call_fallible::<_, ProbeDeclineThenCounterOutput>(
            &w.alice.zome("exchanges_probe"),
            "probe_decline_then_counter",
            ProbeDeclineThenCounter {
                decline: decline_of(&p),
                counter: counter_of(&p, &proposal, &w.alice_grant),
                gap: false,
            },
        )
        .await
        .map_err(|e| format!("{e:?}"));
    refused(alice, "only the counterparty responds", "the proposal's author countering");

    // Carol is a member but not a party.
    let carol = w.conductors[2]
        .call_fallible::<_, ProbeDeclineThenCounterOutput>(
            &w.carol.zome("exchanges_probe"),
            "probe_decline_then_counter",
            ProbeDeclineThenCounter {
                decline: decline_of(&p),
                counter: counter_of(&p, &proposal, &w.carol_grant),
                gap: false,
            },
        )
        .await
        .map_err(|e| format!("{e:?}"));
    refused(carol, "only the counterparty responds", "a third member countering");

    // Alice writing a counter entry alone, with no decline of her own: the
    // counter names a decline that is not a response.
    let mut forged = counter_of(&p, &proposal, &w.alice_grant);
    // Written by Alice, so Bob is the other party: everything about it is
    // valid except who wrote it, which is the rule under test.
    forged.counterparty = proposal.counterparty.clone();
    forged.counters = Some(Countering { agreement: p.clone(), decline: p.clone() });
    let alone = w.conductors[0]
        .call_fallible::<_, ActionHash>(&w.alice.zome("exchanges_probe"), "probe_create_agreement", forged)
        .await
        .map_err(|e| format!("{e:?}"));
    refused(alone, "only the member a proposal was sent to may counter it", "a counter by the author");

    // Control: Bob, the recipient, through the same probe.
    w.bob_decline_then_counter(&p, counter_of(&p, &proposal, &w.bob_grant), false)
        .await
        .expect("a valid counter through the probe is accepted");
}

// ---------------------------------------------------------------------------
// The grant an agreement rests on
// ---------------------------------------------------------------------------

/// An agreement carries the member grant its author holds (#378). Bob, the
/// right member to counter, sends a counter that is valid in every other way
/// with no grant, then with Alice's. Both are refused for the grant; the same
/// counter with his own is accepted.
///
/// **To make this go red:** remove the `check_act` call from
/// `validate_agreement` in `exchanges_integrity/src/lib.rs`. Both forgeries
/// are then written.
#[tokio::test(flavor = "multi_thread")]
async fn an_agreement_carries_the_member_grant_its_author_holds() {
    let w = world().await;
    let (p, proposal) = w.propose().await;

    let mut no_grant = counter_of(&p, &proposal, &w.bob_grant);
    no_grant.grant = None;
    refused(
        w.bob_decline_then_counter(&p, no_grant, false).await,
        "an agreement is a role act: this write needs a grant for Participate",
        "a counter with no grant",
    );

    refused(
        w.bob_decline_then_counter(&p, counter_of(&p, &proposal, &w.alice_grant), false).await,
        "an agreement is a role act: the grant carried is held by someone else",
        "a counter with Alice's grant",
    );

    // Control: the same counter with Bob's own grant.
    w.bob_decline_then_counter(&p, counter_of(&p, &proposal, &w.bob_grant), false)
        .await
        .expect("a counter with its author's member grant is accepted");
}

// ---------------------------------------------------------------------------
// The decline
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_counter_carries_its_own_decline() {
    let w = world().await;
    let (p, proposal) = w.propose().await;
    let (other, _) = w.propose().await;

    // The decline must be of the proposal being countered: Bob declines `other`
    // but the counter answers `p`.
    let mismatched = w.conductors[1]
        .call_fallible::<_, ProbeDeclineThenCounterOutput>(
            &w.bob.zome("exchanges_probe"),
            "probe_decline_then_counter",
            ProbeDeclineThenCounter {
                decline: decline_of(&other),
                counter: counter_of(&p, &proposal, &w.bob_grant),
                gap: false,
            },
        )
        .await
        .map_err(|e| format!("{e:?}"));
    refused(mismatched, "must be of the proposal it counters", "a decline of a different proposal");

    // The "decline" must decline: an acceptance cannot back a counter.
    let accepting = w.conductors[1]
        .call_fallible::<_, ProbeDeclineThenCounterOutput>(
            &w.bob.zome("exchanges_probe"),
            "probe_decline_then_counter",
            ProbeDeclineThenCounter {
                decline: Response { agreement: p.clone(), accepted: true, note: String::new() },
                counter: counter_of(&p, &proposal, &w.bob_grant),
                gap: false,
            },
        )
        .await
        .map_err(|e| format!("{e:?}"));
    refused(accepting, "must decline the proposal", "an acceptance backing a counter");

    // The decline must be a response at all: here it names the interest.
    let mut not_a_response = counter_of(&p, &proposal, &w.bob_grant);
    not_a_response.counters = Some(Countering { agreement: p.clone(), decline: w.interest.clone() });
    let r = w.conductors[1]
        .call_fallible::<_, ActionHash>(&w.bob.zome("exchanges_probe"), "probe_create_agreement", not_a_response)
        .await
        .map_err(|e| format!("{e:?}"));
    assert!(r.is_err(), "a counter naming something that is not a response must be refused");

    // The counter must come immediately after the decline on Bob's chain.
    let gap = w.bob_decline_then_counter(&p, counter_of(&p, &proposal, &w.bob_grant), true).await;
    refused(gap, "immediately after its decline", "a counter written after another action");

    // Control.
    w.bob_decline_then_counter(&p, counter_of(&p, &proposal, &w.bob_grant), false)
        .await
        .expect("a valid counter through the probe is accepted");
}

// ---------------------------------------------------------------------------
// Forks: one response per proposal, one counter per decline
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_negotiation_cannot_be_forked() {
    let w = world().await;
    let (p, proposal) = w.propose().await;

    // Bob counters through the real coordinator.
    let first: Record = w.conductors[1]
        .call(
            &w.bob.zome("exchanges"),
            "counter_agreement",
            json!({
                "agreement": p,
                "primary_quantity": { "value": "3", "unit": "h" },
                "reciprocal_quantity": { "value": "2", "unit": "Time bank hours" },
                "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
            }),
        )
        .await;
    let first_entry: Agreement = first.entry().to_app_option().unwrap().expect("counter");
    let used_decline = first_entry.counters.clone().unwrap().decline;
    w.sync().await;

    // A second decline of the same proposal, then a second counter: the decline
    // is refused because Bob has already responded.
    let fork = w.bob_decline_then_counter(&p, counter_of(&p, &proposal, &w.bob_grant), false).await;
    refused(fork, "already responded to this proposal", "a second decline and counter");

    // A second response on its own: refused the same way.
    let second = w.conductors[1]
        .call_fallible::<_, ActionHash>(&w.bob.zome("exchanges_probe"), "probe_create_response", decline_of(&p))
        .await
        .map_err(|e| format!("{e:?}"));
    refused(second, "already responded to this proposal", "a second decline");
    let accept_after = w.conductors[1]
        .call_fallible::<_, ActionHash>(
            &w.bob.zome("exchanges_probe"),
            "probe_create_response",
            Response { agreement: p.clone(), accepted: true, note: String::new() },
        )
        .await
        .map_err(|e| format!("{e:?}"));
    refused(accept_after, "already responded to this proposal", "accepting after declining");

    // A second counter reusing the first counter's decline: it does not follow
    // that decline on the chain, so it is refused.
    let mut reuse = counter_of(&p, &proposal, &w.bob_grant);
    reuse.counters = Some(Countering { agreement: p.clone(), decline: used_decline });
    let r = w.conductors[1]
        .call_fallible::<_, ActionHash>(&w.bob.zome("exchanges_probe"), "probe_create_agreement", reuse)
        .await
        .map_err(|e| format!("{e:?}"));
    refused(r, "immediately after its decline", "a second counter reusing a decline");

    // The record still reads as one negotiation.
    let ex: ExchangeView = w.conductors[0]
        .call(&w.alice.zome("exchanges"), "get_exchange", p.clone())
        .await;
    assert_eq!(ex.status, "Declined");

    // Control: a different, still-open proposal can be responded to once.
    let (open, _) = w.propose().await;
    w.conductors[1]
        .call_fallible::<_, ActionHash>(&w.bob.zome("exchanges_probe"), "probe_create_response", decline_of(&open))
        .await
        .expect("a first response through the probe is accepted");
}

/// Just enough of the exchange read model to check the status.
#[derive(Debug, Serialize, Deserialize)]
struct ExchangeView {
    status: String,
}

// ---------------------------------------------------------------------------
// What a counter may change
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_counter_changes_only_quantities_and_timeframe() {
    let mut w = world().await;
    let (p, proposal) = w.propose().await;
    let elsewhere: Record = w.conductors[2]
        .call(&w.carol.zome("offers"), "create_offer", sample_offer("Something else", w.service_type.clone(), w.medium.clone()))
        .await;
    let elsewhere = elsewhere.signed_action.hashed.hash.clone();
    // Bob may hold one live interest per listing (#354), so he withdraws the
    // first (the proposal above still names it) before showing interest again.
    // The later proposals use the new one.
    let _: ActionHash = w.conductors[1]
        .call(&w.bob.zome("exchanges"), "withdraw_interest", w.interest.clone())
        .await;
    let second_interest: Record = w.conductors[1]
        .call(&w.bob.zome("exchanges"), "create_interest", json!({ "listing": w.offer, "listing_type": "Offer" }))
        .await;
    let second_interest = second_interest.signed_action.hashed.hash.clone();
    w.interest = second_interest.clone();
    w.sync().await;

    type Change = (&'static str, &'static str, Box<dyn Fn(&mut Agreement)>);
    let changes: Vec<Change> = vec![
        // Caught first by the rule that an agreement's interest is on its
        // listing; the cross-listing counter has its own test below.
        ("the listing", "", {
            let e = elsewhere.clone();
            Box::new(move |a| a.listing = e.clone())
        }),
        ("the listing type", "listing type", Box::new(|a| a.listing_type = "Request".into())),
        // Bob's renewed interest on the same offer: valid on its own, so only
        // the counter rule can catch it.
        ("the interest", "keeps the listing, the interest and the parties", {
            let i = second_interest.clone();
            Box::new(move |a| a.interest = i.clone())
        }),
        ("the provider", "", Box::new(|a| std::mem::swap(&mut a.provider, &mut a.receiver))),
        // To another medium the listing names, with the return moved into it, so the
        // medium rule (#234) passes and only the counter rule can refuse it.
        ("the medium", "keeps the medium of exchange and the terms text", {
            let pounds = w.pounds.clone();
            Box::new(move |a| {
                a.medium = "Pounds".into();
                a.medium_hash = pounds.clone();
                a.reciprocal.resource_conforms_to = "Pounds".into();
                a.reciprocal.quantity = Some(Quantity { value: "2".into(), unit: "Pounds".into() });
            })
        }),
        ("the terms text", "keeps the medium of exchange and the terms text", Box::new(|a| a.terms = "Different words".into())),
        ("the primary service", "keeps both services", Box::new(|a| a.primary.resource_conforms_to = "Plumbing".into())),
        // A currency return must be in the agreement's medium (#234), so a counter
        // that changes only the return's currency, kind or unit is refused by that
        // rule before the counter rule is reached. Either way it never stands.
        ("the return currency", "a currency return is in the agreement's medium of exchange", Box::new(|a| a.reciprocal.resource_conforms_to = "Pounds".into())),
        ("the return kind", "a gift needs a base medium other than Service Exchange", Box::new(|a| {
            a.reciprocal.resource_kind = "Gift".into();
            a.reciprocal.resource_conforms_to = String::new();
            a.reciprocal.quantity = None;
        })),
        ("the primary unit", "keeps each quantity's unit", Box::new(|a| {
            a.primary.quantity = Some(Quantity { value: "2".into(), unit: "days".into() });
        })),
        ("the return unit", "a currency return is in the agreement's medium of exchange", Box::new(|a| {
            a.reciprocal.quantity = Some(Quantity { value: "2".into(), unit: "Pounds".into() });
        })),
        ("the primary direction", "", Box::new(|a| a.primary.direction = "Receive".into())),
        ("nothing at all", "changes a quantity or the timeframe", Box::new(|a| {
            a.delivery_timeframe = Timeframe::Preset(TimeframePreset::WithinTwoWeeks);
        })),
    ];

    for (what, reason, change) in changes {
        let mut counter = counter_of(&p, &proposal, &w.bob_grant);
        change(&mut counter);
        let result = w.bob_decline_then_counter(&p, counter, false).await;
        if reason.is_empty() {
            // Caught by an earlier rule (the parties or the term shape); the
            // point is that it never stands.
            assert!(result.is_err(), "changing {what} must be refused");
        } else {
            refused(result, reason, &format!("changing {what}"));
        }
    }

    // Each permitted change alone is accepted: primary quantity, return
    // quantity, return quantity removed, timeframe. Each needs an open proposal.
    let permitted: Vec<(&str, Box<dyn Fn(&mut Agreement)>)> = vec![
        ("the primary quantity", Box::new(|a| {
            a.delivery_timeframe = Timeframe::Preset(TimeframePreset::WithinTwoWeeks);
            a.primary.quantity = Some(Quantity { value: "5".into(), unit: "h".into() });
        })),
        ("the return quantity", Box::new(|a| {
            a.delivery_timeframe = Timeframe::Preset(TimeframePreset::WithinTwoWeeks);
            a.reciprocal.quantity = Some(Quantity { value: "9".into(), unit: "Time bank hours".into() });
        })),
        ("removing the return quantity", Box::new(|a| {
            a.delivery_timeframe = Timeframe::Preset(TimeframePreset::WithinTwoWeeks);
            a.reciprocal.quantity = None;
        })),
        ("the timeframe", Box::new(|_| {})),
    ];
    for (what, change) in permitted {
        let (open, proposal) = w.propose().await;
        let mut counter = counter_of(&open, &proposal, &w.bob_grant);
        change(&mut counter);
        w.bob_decline_then_counter(&open, counter, false)
            .await
            .unwrap_or_else(|e| panic!("changing only {what} must be accepted: {e}"));
    }
}

// ---------------------------------------------------------------------------
// What a counter may name
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_counter_names_a_real_proposal() {
    let w = world().await;
    let (p, proposal) = w.propose().await;

    // `counters.agreement` naming the interest, which is not an agreement.
    let mut forged = counter_of(&p, &proposal, &w.bob_grant);
    forged.counters = Some(Countering { agreement: w.interest.clone(), decline: p.clone() });
    let r = w.conductors[1]
        .call_fallible::<_, ActionHash>(&w.bob.zome("exchanges_probe"), "probe_create_agreement", forged)
        .await
        .map_err(|e| format!("{e:?}"));
    assert!(r.is_err(), "a counter naming something that is not an agreement must be refused");

    // `counters.agreement` naming a hash that does not exist.
    let mut missing = counter_of(&p, &proposal, &w.bob_grant);
    missing.counters = Some(Countering {
        agreement: ActionHash::from_raw_36(vec![7; 36]),
        decline: p.clone(),
    });
    let r = w.conductors[1]
        .call_fallible::<_, ActionHash>(&w.bob.zome("exchanges_probe"), "probe_create_agreement", missing)
        .await
        .map_err(|e| format!("{e:?}"));
    assert!(r.is_err(), "a counter naming a missing proposal must be refused");

    // Countering a proposal on another listing with this one's terms.
    let other_offer: Record = w.conductors[0]
        .call(&w.alice.zome("offers"), "create_offer", {
            let mut offer = sample_offer("Second offer", w.service_type.clone(), w.medium.clone());
            offer.medium_of_exchange_hashes.push(w.currency.clone());
            offer
        })
        .await;
    let other_offer = other_offer.signed_action.hashed.hash.clone();
    w.sync().await;
    let other_interest: Record = w.conductors[1]
        .call(&w.bob.zome("exchanges"), "create_interest", json!({ "listing": other_offer, "listing_type": "Offer" }))
        .await;
    let other_interest = other_interest.signed_action.hashed.hash.clone();
    w.sync().await;
    let q_input = serde_json::to_value(&proposal).unwrap();
    let q: Record = w.conductors[0]
        .call(
            &w.alice.zome("exchanges"),
            "create_agreement",
            json!({
                "listing": other_offer,
                "listing_type": "Offer",
                "interest": other_interest,
                "primary": q_input["primary"],
                "reciprocal": q_input["reciprocal"],
                "medium": proposal.medium,
                "medium_hash": proposal.medium_hash,
                "terms": proposal.terms,
                "delivery_timeframe": proposal.delivery_timeframe
            }),
        )
        .await;
    let q = q.signed_action.hashed.hash.clone();
    w.sync().await;
    let cross = w.bob_decline_then_counter(&q, counter_of(&q, &proposal, &w.bob_grant), false).await;
    refused(cross, "keeps the listing, the interest and the parties", "countering across listings");

    // Control.
    w.bob_decline_then_counter(&p, counter_of(&p, &proposal, &w.bob_grant), false)
        .await
        .expect("a valid counter through the probe is accepted");
}

// ---------------------------------------------------------------------------
// The forward link
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_counter_link_points_at_the_real_counter() {
    let w = world().await;
    let (p, proposal) = w.propose().await;
    let (unrelated, _) = w.propose().await;
    let real = w
        .bob_decline_then_counter(&p, counter_of(&p, &proposal, &w.bob_grant), false)
        .await
        .expect("counter");
    w.sync().await;

    let link = |base: &ActionHash, target: &ActionHash| ProbeLink { base: base.clone(), target: target.clone() };
    let attempts = [
        ("to an agreement that is not a counter", link(&p, &unrelated)),
        ("to a counter of a different proposal", link(&unrelated, &real.counter)),
        ("from something that is not an agreement", link(&w.interest, &real.counter)),
        ("to something that is not an agreement", link(&p, &real.decline)),
    ];
    for (what, input) in attempts {
        let r = w.conductors[1]
            .call_fallible::<_, ActionHash>(&w.bob.zome("exchanges_probe"), "probe_create_counter_link", input)
            .await
            .map_err(|e| format!("{e:?}"));
        assert!(r.is_err(), "a counter link {what} must be refused");
    }

    // Control: the true link, from the proposal to its counter.
    w.conductors[1]
        .call_fallible::<_, ActionHash>(
            &w.bob.zome("exchanges_probe"),
            "probe_create_counter_link",
            link(&p, &real.counter),
        )
        .await
        .expect("the true counter link is accepted");
}

// ---------------------------------------------------------------------------
// One live interest per member per listing (#354)
// ---------------------------------------------------------------------------

/// Bob already holds a live interest in Alice's offer (the world's). A second
/// one written past `create_interest`, so past the coordinator's look at his
/// own chain, is refused by validation with the rule named. Carol's first
/// through the same probe is accepted, and once Bob withdraws his, a new one
/// of his is accepted too.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_live_interest_is_refused_past_the_coordinator() {
    let w = world().await;
    let bob_user = member_hash(&w.conductors[1], &w.bob).await;
    let bobs = Interest {
        listing: w.offer.clone(),
        listing_type: "Offer".into(),
        user: bob_user,
        grant: Some(w.bob_grant.clone()),
    };

    let second = w.conductors[1]
        .call_fallible::<_, ActionHash>(&w.bob.zome("exchanges_probe"), "probe_create_interest", bobs.clone())
        .await
        .map_err(|e| format!("{e:?}"));
    refused(
        second,
        "this member already has an interest in this listing",
        "a second live interest past the coordinator",
    );

    // Control: Carol's first interest, through the same probe.
    let carol_user = member_hash(&w.conductors[2], &w.carol).await;
    w.conductors[2]
        .call_fallible::<_, ActionHash>(
            &w.carol.zome("exchanges_probe"),
            "probe_create_interest",
            Interest {
                listing: w.offer.clone(),
                listing_type: "Offer".into(),
                user: carol_user,
                grant: Some(w.carol_grant.clone()),
            },
        )
        .await
        .expect("a first interest through the probe is accepted");

    // Withdrawn, the slot is free again: Bob's new one through the probe is accepted.
    let _: ActionHash = w.conductors[1]
        .call(&w.bob.zome("exchanges"), "withdraw_interest", w.interest.clone())
        .await;
    w.conductors[1]
        .call_fallible::<_, ActionHash>(&w.bob.zome("exchanges_probe"), "probe_create_interest", bobs)
        .await
        .expect("after withdrawing, an interest through the probe is accepted");
}

/// The bound of the chain read cannot be moved by naming a later Create as the user.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_live_interest_cannot_name_a_later_create_as_its_user() {
    let w = world().await;
    let own: Record = w.conductors[1]
        .call(&w.bob.zome("offers"), "create_offer", sample_offer("Bob's own offer", w.service_type.clone(), w.medium.clone()))
        .await;
    let own = own.signed_action.hashed.hash.clone();
    w.sync().await;
    let second = w.conductors[1]
        .call_fallible::<_, ActionHash>(
            &w.bob.zome("exchanges_probe"),
            "probe_create_interest",
            Interest {
                listing: w.offer.clone(),
                listing_type: "Offer".into(),
                user: own,
                grant: Some(w.bob_grant.clone()),
            },
        )
        .await
        .map_err(|e| format!("{e:?}"));
    refused(
        second,
        "this member already has an interest in this listing",
        "a second live interest naming a later Create as its user",
    );
}

// ---------------------------------------------------------------------------
// The medium and the return (#234)
// ---------------------------------------------------------------------------

/// **An agreement names a medium its listing names, and a return that fits it**, past
/// the coordinator. Each forgery is Alice's own fresh proposal, written through the
/// probe, so each is refused only for the rule it names: validation checks the medium
/// before the grant, and everything else is copied from a valid proposal.
///
/// The shared offer names Free/Pay it Forward, Time bank hours (a currency) and Service
/// Exchange. Alice provides; Bob, the interested member, gives the return.
#[tokio::test(flavor = "multi_thread")]
async fn an_agreements_medium_and_return_are_checked_past_the_coordinator() {
    let w = world().await;
    let (_, proposal) = w.propose().await;
    let unlisted = a_currency(&w.conductors[0], &w.alice, "GBP", "Pounds").await;
    let bobs: Record = w.conductors[1]
        .call(&w.bob.zome("offers"), "create_offer", sample_offer("Dog walking", w.service_type.clone(), w.medium.clone()))
        .await;
    let bobs = bobs.action_address().clone();
    w.sync().await;

    let base = || {
        let mut fresh = proposal.clone();
        fresh.grant = Some(w.alice_grant.clone());
        fresh.counters = None;
        fresh
    };
    let term = |kind: &str, what: &str| ExchangeTerm {
        direction: "Receive".into(),
        resource_conforms_to: what.into(),
        resource_kind: kind.into(),
        quantity: None,
    };
    let under = |medium: &ActionHash, name: &str, back: ExchangeTerm, offer: Option<ActionHash>| {
        let mut forged = base();
        forged.medium_hash = medium.clone();
        forged.medium = name.into();
        // The label read from the medium's original, unless a case names a revision.
        forged.medium_revision = None;
        forged.reciprocal = back;
        forged.reciprocal_offer = offer;
        forged
    };
    let w = &w;
    let write = |forged: Agreement| async move {
        w.conductors[0]
            .call_fallible::<_, ActionHash>(&w.alice.zome("exchanges_probe"), "probe_create_agreement", forged)
            .await
            .map_err(|e| format!("{e:?}"))
    };
    let se = &w.service_exchange;

    let cases: Vec<(&str, &str, Agreement)> = vec![
        ("must be an original medium of exchange", "a medium that is not a medium", under(&w.offer, "Time bank hours", proposal.reciprocal.clone(), None)),
        ("must be one its listing names", "a medium the listing does not name", under(&unlisted, "Pounds", term("Currency", "Pounds"), None)),
        ("not to be decided", "a return still to be decided", under(&w.medium, "Free/Pay it Forward", term("Tbd", ""), None)),
        ("needs a currency medium", "a currency return under a base medium", under(&w.medium, "Free/Pay it Forward", term("Currency", "Free/Pay it Forward"), None)),
        ("in the agreement's medium", "a currency return in another unit", under(&w.currency, "Time bank hours", term("Currency", "Pounds"), None)),
        ("a gift needs a base medium other than Service Exchange", "a gift under Service Exchange", under(se, "Service Exchange", term("Gift", ""), None)),
        ("a gift needs a base medium other than Service Exchange", "a gift under a currency", under(&w.currency, "Time bank hours", term("Gift", ""), None)),
        ("needs the Service Exchange medium", "a service return under a currency", under(&w.currency, "Time bank hours", term("Service", "Dog walking"), Some(bobs.clone()))),
        ("names the offer of the member who gives it", "a service return naming no offer", under(se, "Service Exchange", term("Service", "Dog walking"), None)),
        ("must be an original offer", "a service return naming something that is not an offer", under(se, "Service Exchange", term("Service", "Dog walking"), Some(w.interest.clone()))),
        ("written by the member who gives the return", "a service return naming the provider's own offer", under(se, "Service Exchange", term("Service", "Web design review"), Some(w.offer.clone()))),
        ("names its offer's title", "a service return naming another title", under(se, "Service Exchange", term("Service", "Hedge trimming"), Some(bobs.clone()))),
        ("only a service return names an offer", "a gift naming an offer", under(&w.medium, "Free/Pay it Forward", term("Gift", ""), Some(bobs.clone()))),
        ("medium label is the name", "a label that is not the medium's name", under(&w.medium, "Pay it forward", term("Gift", ""), None)),
        ("medium revision is a revision of its medium", "a medium revision that is another record", {
            let mut forged = under(&w.medium, "Free/Pay it Forward", term("Gift", ""), None);
            forged.medium_revision = Some(w.offer.clone());
            forged
        }),
        ("offer revision is a revision of its offer", "a return offer revision that is another record", {
            let mut forged = under(se, "Service Exchange", term("Service", "Dog walking"), Some(bobs.clone()));
            forged.reciprocal_offer_revision = Some(w.offer.clone());
            forged
        }),
        ("listing revision is a revision of its listing", "a listing revision that is another record", {
            let mut forged = base();
            forged.listing_revision = Some(w.interest.clone());
            forged
        }),
    ];
    for (reason, what, forged) in cases {
        refused(write(forged).await, reason, what);
    }

    // Controls: each kind of return, written as validation wants it.
    write(under(&w.medium, "Free/Pay it Forward", term("Gift", ""), None)).await.expect("a gift under Free/Pay it Forward is accepted");
    write(under(se, "Service Exchange", term("Service", "Dog walking"), Some(bobs.clone())))
        .await
        .expect("a service return naming Bob's offer by its title is accepted");
    write(base()).await.expect("the currency proposal itself, written fresh, is accepted");
}

/// **A medium keeps its code and exchange type** (#234): an agreement's rules read them
/// from the medium's original entry. Its name may still change.
#[tokio::test(flavor = "multi_thread")]
async fn a_medium_keeps_its_code_and_type_when_edited() {
    let w = world().await;
    // Approval may itself write a revision, so each edit follows the latest.
    let latest: Option<Record> = w.conductors[0]
        .call(&w.alice.zome("mediums_of_exchange"), "get_latest_medium_of_exchange_record", w.currency.clone())
        .await;
    let latest = latest.expect("the medium").action_address().clone();
    let edit = |code: &str, name: &str, exchange_type: &str| {
        let mut medium = sample_medium_of_exchange(code, name).medium_of_exchange;
        medium.exchange_type = exchange_type.to_string();
        json!({
            "original_action_hash": w.currency,
            "previous_action_hash": latest,
            "updated_medium_of_exchange": medium,
        })
    };
    let w = &w;
    let update = |input: serde_json::Value| async move {
        w.conductors[0]
            .call_fallible::<_, Record>(&w.alice.zome("mediums_of_exchange"), "update_medium_of_exchange", input)
            .await
            .map_err(|e| format!("{e:?}"))
    };
    let reason = "a medium of exchange keeps its code and exchange type";
    refused(update(edit("TBH", "Time bank hours", "base")).await, reason, "an edit to the exchange type");
    refused(update(edit("HOURS", "Time bank hours", "currency")).await, reason, "an edit to the code");
    update(edit("TBH", "Community hours", "currency")).await.expect("a new name is accepted");
}

/// A first proposal's listing side is the listing's poster or, on an organisation's
/// listing, someone holding ManageListings there (stewarding step 3).
/// Bob, who showed interest in Alice's personal offer, writes a proposal naming
/// Carol as its provider. Bob is a party (the interested member) and the counterparty
/// is the other side as named, so the listing-side rule is the only one it breaks.
/// **To make it go red:** drop the `ListingSideCannotStand` check in the exchanges
/// integrity zome (the stewarding mutation legs do this).
#[tokio::test(flavor = "multi_thread")]
async fn a_proposals_listing_side_is_its_poster_or_stands_for_it() {
    let w = world().await;
    let (_p, proposal) = w.propose().await;
    let carol_user = member_hash(&w.conductors[2], &w.carol).await;

    let mut carol_for_bob = proposal.clone();
    carol_for_bob.provider = carol_user.clone();
    carol_for_bob.counterparty = carol_user;
    carol_for_bob.counters = None;
    carol_for_bob.grant = Some(w.bob_grant.clone());
    let forged = w.conductors[1]
        .call_fallible::<_, ActionHash>(&w.bob.zome("exchanges_probe"), "probe_create_agreement", carol_for_bob)
        .await
        .map_err(|e| format!("{e:?}"));
    refused(
        forged,
        "an agreement's listing side is its poster or holds ManageListings",
        "a proposal naming someone else as the poster's side",
    );
}
