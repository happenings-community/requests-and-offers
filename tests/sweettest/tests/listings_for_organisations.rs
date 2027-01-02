//! Listings posted for an organisation, removal and restore, and an organisation's
//! people standing for its listings in exchanges (stewarding step 3; rulings 29, 38,
//! 51, 52, 53).
//!
//! Cast: Alice (progenitor, administrator); Bob, who creates an organisation, Alice
//! approves it, so he is its coordinator; Carol, a member Bob invites as a second
//! coordinator; Mallory, an accepted member with the forge zome, who writes past the
//! coordinator what a modified client would.
//!
//! Red legs, each in the shared rules unless named:
//! - `utils/src/listing_authority.rs`: in `check_listing_authority`, accept any
//!   organisation grant on a create; let an update change the organisation; let
//!   anyone remove or restore; let a creator restore a moderator's removal.
//! - `check_listing_organisation_link`: return `Valid`.
//! - `exchanges_integrity`: make `stands_for_listing` return `true`.

use holochain::prelude::*;
use holochain::sweettest::*;
use requests_and_offers_sweettest::common::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Every field of an `Offer` entry, the organisation and reason included, so Mallory
/// can write one past the coordinator.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct FullOffer {
    title: String,
    description: String,
    time_preference: String,
    time_zone: Option<String>,
    interaction_type: String,
    links: Vec<String>,
    #[serde(default)]
    timeframe: Option<Timeframe>,
    #[serde(default)]
    time_estimate_hours: Option<String>,
    #[serde(default)]
    amount: Option<Quantity>,
    status: String,
    #[serde(default)]
    grant: Option<ActionHash>,
    #[serde(default)]
    organization: Option<ActionHash>,
    #[serde(default)]
    organization_grant: Option<ActionHash>,
    #[serde(default)]
    status_reason: Option<String>,
    #[serde(default)]
    service_type_hash: Option<ActionHash>,
    #[serde(default)]
    service_type_approval: Option<ActionHash>,
    #[serde(default)]
    medium_of_exchange_hashes: Vec<ActionHash>,
    #[serde(default)]
    medium_of_exchange_approvals: Vec<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(FullOffer);

/// A `Response` entry, with the stand-in's grant.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ForgedResponse {
    agreement: ActionHash,
    accepted: bool,
    note: String,
    listing_grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(ForgedResponse);

#[derive(Debug, Deserialize)]
struct Exchange {
    status: String,
}

fn reason<T, E: std::fmt::Debug>(outcome: Result<T, E>) -> Result<T, String> {
    outcome.map_err(|e| format!("{e:?}"))
}

fn refused<T: std::fmt::Debug>(outcome: &Result<T, String>, why: &str, what: &str) {
    match outcome {
        Ok(v) => panic!("{what}: expected a refusal naming \"{why}\", but it was accepted: {v:?}"),
        Err(e) => assert!(e.contains(why), "{what}: refused, but not for \"{why}\". The error was: {e}"),
    }
}

async fn user_of(conductor: &SweetConductor, cell: &SweetCell) -> ActionHash {
    let links: Vec<Link> = conductor
        .call(&cell.zome("users_organizations"), "get_agent_user", cell.agent_pubkey().clone())
        .await;
    links[0].target.clone().into_action_hash().unwrap()
}

async fn zome_index(conductor: &SweetConductor, mallory: &SweetCell, name: &str) -> u8 {
    let names: Vec<String> = conductor.call(&mallory.zome("forge"), "integrity_zome_names", ()).await;
    names.iter().position(|n| n == name).unwrap_or_else(|| panic!("{name} not in {names:?}")) as u8
}

async fn forge_entry<E: TryInto<SerializedBytes>>(
    conductor: &SweetConductor,
    mallory: &SweetCell,
    zome: &str,
    entry_index: u8,
    entry: E,
) -> Result<ActionHash, String>
where
    E::Error: std::fmt::Debug,
{
    let zome_index = zome_index(conductor, mallory, zome).await;
    let bytes: SerializedBytes = entry.try_into().expect("serializes");
    reason(
        conductor
            .call_fallible(
                &mallory.zome("forge"),
                "forge_entry",
                json!({ "zome_index": zome_index, "entry_index": entry_index, "entry": bytes }),
            )
            .await,
    )
}

async fn forge_update<E: TryInto<SerializedBytes>>(
    conductor: &SweetConductor,
    mallory: &SweetCell,
    original: &ActionHash,
    entry: E,
) -> Result<ActionHash, String>
where
    E::Error: std::fmt::Debug,
{
    let bytes: SerializedBytes = entry.try_into().expect("serializes");
    reason(
        conductor
            .call_fallible(&mallory.zome("forge"), "forge_update", json!({ "original_action_hash": original, "entry": bytes }))
            .await,
    )
}

async fn grant_for(conductor: &SweetConductor, cell: &SweetCell, role: &str, scope: Option<&ActionHash>) -> ActionHash {
    let records: Vec<Record> = conductor
        .call(&cell.zome("administration"), "get_agent_grants", cell.agent_pubkey().clone())
        .await;
    records
        .into_iter()
        .find(|r| {
            let g: RoleGrant = r.entry().to_app_option().unwrap().expect("grant");
            g.role == role && g.scope.as_ref() == scope
        })
        .unwrap_or_else(|| panic!("no {role} grant"))
        .action_address()
        .clone()
}

fn offer_of(record: &Record) -> FullOffer {
    record.entry().to_app_option().unwrap().expect("an offer entry")
}

struct World {
    conductors: SweetConductorBatch,
    alice: SweetCell,
    bob: SweetCell,
    carol: SweetCell,
    mallory: SweetCell,
    org: ActionHash,
    service_type: ActionHash,
    fpf: ActionHash,
    /// Bob's offer, posted for the organisation.
    offer: ActionHash,
}

impl World {
    async fn sync(&self) {
        await_consistency_s(30, [&self.alice, &self.bob, &self.carol, &self.mallory]).await.unwrap();
    }

    async fn latest(&self, i: usize, cell: &SweetCell) -> Record {
        let latest: Option<Record> = self.conductors[i]
            .call(&cell.zome("offers"), "get_latest_offer_record", self.offer.clone())
            .await;
        latest.expect("the offer reads")
    }
}

async fn world() -> World {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(3, true).await;
    let (alice, bob, carol) = (cells[0].clone(), cells[1].clone(), cells[2].clone());
    let all = [&alice, &bob, &carol, &mallory];
    for (i, cell) in all.iter().enumerate() {
        conductors[i]
            .call::<_, Record>(&cell.zome("users_organizations"), "create_user", sample_user(format!("Agent {i}")))
            .await;
        if i == 0 {
            claim_first_administrator_if_open(&conductors[0], cell).await;
        }
    }
    await_consistency_s(30, all).await.unwrap();
    let mut users = Vec::new();
    for (i, cell) in all.iter().enumerate() {
        users.push(user_of(&conductors[i], cell).await);
    }
    for user in &users[1..] {
        accept_entity(&conductors[0], &alice, ENTITY_USERS, user.clone()).await;
    }
    await_consistency_s(30, all).await.unwrap();

    let org: Record = conductors[1]
        .call(&bob.zome("users_organizations"), "create_organization", sample_organization("Bob's"))
        .await;
    let org = org.action_address().clone();
    await_consistency_s(30, all).await.unwrap();
    accept_entity(&conductors[0], &alice, ENTITY_ORGANIZATIONS, org.clone()).await;
    await_consistency_s(30, all).await.unwrap();
    invite_and_accept(
        (&conductors[1], &bob),
        "users_organizations",
        "invite_coordinator_to_organization",
        json!({ "organization_original_action_hash": org, "user_original_action_hash": users[2] }),
        (&conductors[2], &carol),
        &all,
    )
    .await;

    let service_type = a_service_type(&conductors[0], &alice, "Web Design").await;
    let fpf = a_medium(&conductors[0], &alice, "PIF", "Free/Pay it Forward").await;
    await_consistency_s(30, all).await.unwrap();

    let mut input = sample_offer("Bob's org offer", service_type.clone(), fpf.clone());
    input.organization = Some(org.clone());
    let offer: Record = conductors[1].call(&bob.zome("offers"), "create_offer", input).await;
    let offer = offer.action_address().clone();
    await_consistency_s(30, all).await.unwrap();

    World { conductors, alice, bob, carol, mallory, org, service_type, fpf, offer }
}

/// A listing posted for an organisation names it, with the poster's grant to post
/// there, and the organisation's other coordinator changes it; a member outside it
/// cannot.
#[tokio::test(flavor = "multi_thread")]
async fn a_listing_posted_for_an_organisation_is_managed_by_its_coordinators() {
    let w = world().await;

    let posted = offer_of(&w.latest(0, &w.alice).await);
    assert_eq!(posted.organization.as_ref(), Some(&w.org), "the entry names the organisation");
    assert!(posted.organization_grant.is_some(), "with the poster's grant to post there");

    let listed: Vec<Record> = w.conductors[0]
        .call(&w.alice.zome("offers"), "get_organization_offers", w.org.clone())
        .await;
    assert_eq!(listed.len(), 1, "the organisation lists it");

    // Carol, the second coordinator, edits Bob's listing: it is the organisation's.
    let mut edited = sample_offer("Edited by Carol", w.service_type.clone(), w.fpf.clone()).offer;
    edited.description = "Carol carries on".to_string();
    let revision: Record = w.conductors[2]
        .call(
            &w.carol.zome("offers"),
            "update_offer",
            json!({
                "original_action_hash": w.offer,
                "previous_action_hash": w.offer,
                "updated_offer": edited,
                "service_type_hash": w.service_type,
                "medium_of_exchange_hashes": [w.fpf],
            }),
        )
        .await;
    w.sync().await;
    let latest = offer_of(&w.latest(0, &w.alice).await);
    assert_eq!(latest.title, "Edited by Carol");
    assert_eq!(latest.organization.as_ref(), Some(&w.org), "the organisation stays");

    // Bob still posted it (#692): the creator is read from the chain root, so asking
    // with Carol's revision names Bob, not Carol, the last editor.
    let bob_links: Vec<Link> = w.conductors[1]
        .call(&w.bob.zome("users_organizations"), "get_agent_user", w.bob.agent_pubkey().clone())
        .await;
    let bob_user = bob_links[0].target.clone().into_action_hash().unwrap();
    let creator: Option<ActionHash> = w.conductors[0]
        .call(&w.alice.zome("offers"), "get_offer_creator", revision.action_address().clone())
        .await;
    assert_eq!(creator, Some(bob_user), "a revision by Carol leaves Bob as the creator");

    // Mallory, a member outside it, is refused, at the coordinator and past it.
    let attempt = reason(
        w.conductors[3]
            .call_fallible::<_, Record>(
                &w.mallory.zome("offers"),
                "update_offer",
                json!({
                    "original_action_hash": w.offer,
                    "previous_action_hash": w.offer,
                    "updated_offer": sample_offer("Mallory's edit", w.service_type.clone(), w.fpf.clone()).offer,
                    "service_type_hash": w.service_type,
                    "medium_of_exchange_hashes": [w.fpf],
                }),
            )
            .await,
    );
    assert!(
        attempt.as_ref().is_err_and(|e| e.contains("Not the author")),
        "Mallory may not edit the organisation's listing: {attempt:?}"
    );
    let latest_record = w.latest(3, &w.mallory).await;
    let mut forged = offer_of(&latest_record);
    forged.title = "Mallory's edit".into();
    forged.grant = Some(grant_for(&w.conductors[3], &w.mallory, "member", None).await);
    let past = forge_update(&w.conductors[3], &w.mallory, latest_record.action_address(), forged).await;
    refused(&past, "Changing an offer is a role act", "Mallory editing the organisation's listing past the coordinator");
}

/// Past the coordinator: a member cannot post in an organisation's name, a listing's
/// organisation never changes, and an organisation link must join the organisation the
/// listing names.
#[tokio::test(flavor = "multi_thread")]
async fn posting_for_an_organisation_is_checked_past_the_coordinator() {
    let w = world().await;
    let template = offer_of(&w.latest(3, &w.mallory).await);
    let member = grant_for(&w.conductors[3], &w.mallory, "member", None).await;

    // Mallory's own listing, claiming Bob's organisation with her member grant.
    let mut claim = template.clone();
    claim.title = "In Bob's name".into();
    claim.grant = Some(member.clone());
    claim.organization_grant = Some(member.clone());
    let forged = forge_entry(&w.conductors[3], &w.mallory, "offers_integrity", 0, claim).await;
    refused(&forged, "Posting an offer for an organisation is a role act", "a member posting in an organisation's name");

    // Her own personal listing, then an update moving it into the organisation.
    let mine: Record = w.conductors[3]
        .call(&w.mallory.zome("offers"), "create_offer", sample_offer("Mallory's", w.service_type.clone(), w.fpf.clone()))
        .await;
    w.sync().await;
    let mut moved = offer_of(&mine);
    moved.organization = Some(w.org.clone());
    let moved = forge_update(&w.conductors[3], &w.mallory, mine.action_address(), moved).await;
    refused(&moved, "organisation is set when it is posted and never changes", "moving a listing into an organisation");

    // A link from the organisation to her personal listing.
    let organization_offers = 5u8; // LinkTypes::OrganizationOffers in offers_integrity
    let zome = zome_index(&w.conductors[3], &w.mallory, "offers_integrity").await;
    let link = reason(
        w.conductors[3]
            .call_fallible::<_, ActionHash>(
                &w.mallory.zome("forge"),
                "forge_link",
                json!({
                    "base": AnyLinkableHash::from(w.org.clone()),
                    "target": AnyLinkableHash::from(mine.action_address().clone()),
                    "zome_index": zome,
                    "link_type": organization_offers,
                    "tag": Vec::<u8>::new(),
                }),
            )
            .await,
    );
    refused(&link, "linked only to the organisation its entry names", "linking an organisation to a listing that does not name it");
}

/// An administrator holds PostForOrganisation for every organisation, so for them the
/// only guard against posting "for" something that is not an organisation (a profile, a
/// service type) is the rule that it is one. Mallory, made an administrator, names her
/// own profile with her admin grant.
/// **To make it go red:** drop the `OrganisationNotAnOriginal` check in
/// `utils/src/listing_authority.rs` (the stewarding mutation legs do this).
#[tokio::test(flavor = "multi_thread")]
async fn an_administrator_cannot_post_for_something_that_is_not_an_organisation() {
    let w = world().await;
    let all = [&w.alice, &w.bob, &w.carol, &w.mallory];
    let hers = user_of(&w.conductors[3], &w.mallory).await;
    invite_administrator((&w.conductors[0], &w.alice), &hers, (&w.conductors[3], &w.mallory), &all).await;
    w.sync().await;

    let member = grant_for(&w.conductors[3], &w.mallory, "member", None).await;
    let admin = grant_for(&w.conductors[3], &w.mallory, "admin", None).await;
    let mut for_a_profile = offer_of(&w.latest(3, &w.mallory).await);
    for_a_profile.grant = Some(member);
    for_a_profile.organization = Some(hers);
    for_a_profile.organization_grant = Some(admin);
    for_a_profile.status = "Active".into();
    for_a_profile.status_reason = None;
    let forged = forge_entry(&w.conductors[3], &w.mallory, "offers_integrity", 0, for_a_profile).await;
    refused(&forged, "must be the original record of an organisation", "an administrator posting for her own profile");
}

/// The app refuses a removal of someone else's listing without a reason before
/// writing anything, so validation's own rule is checked here: Mallory, a
/// coordinator of the organisation with the forge zome, writes the removal herself.
#[tokio::test(flavor = "multi_thread")]
async fn a_removal_by_someone_else_needs_a_reason_past_the_coordinator() {
    let w = world().await;
    let all = [&w.alice, &w.bob, &w.carol, &w.mallory];
    let mallory_user = user_of(&w.conductors[3], &w.mallory).await;
    invite_and_accept(
        (&w.conductors[1], &w.bob),
        "users_organizations",
        "invite_coordinator_to_organization",
        json!({ "organization_original_action_hash": w.org, "user_original_action_hash": mallory_user }),
        (&w.conductors[3], &w.mallory),
        &all,
    )
    .await;
    w.sync().await;

    let latest = w.latest(3, &w.mallory).await;
    let grant = grant_for(&w.conductors[3], &w.mallory, "org_coordinator", Some(&w.org)).await;

    let mut unexplained = offer_of(&latest);
    unexplained.status = "Removed".into();
    unexplained.status_reason = None;
    unexplained.grant = Some(grant.clone());
    let forged = forge_update(&w.conductors[3], &w.mallory, latest.action_address(), unexplained).await;
    refused(&forged, "someone else posted needs a reason", "a coordinator's own write removing a listing without a reason");

    // The same write with a reason is accepted, so the refusal above is the reason rule.
    let mut explained = offer_of(&latest);
    explained.status = "Removed".into();
    explained.status_reason = Some("Out of date".into());
    explained.grant = Some(grant);
    let written = forge_update(&w.conductors[3], &w.mallory, latest.action_address(), explained).await;
    assert!(written.is_ok(), "a coordinator's own removal with a reason is accepted: {written:?}");
}

/// Removal and restore: a coordinator removes the organisation's listing with a reason;
/// it leaves the organisation's list and the active list; its creator cannot undo a
/// coordinator's removal; the coordinator restores it. Past the coordinator, a member
/// cannot remove someone else's listing; through the app, a removed listing takes no
/// edit (past the coordinator: `a_removal_stands_until_a_restore_follows_it`).
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinator_removes_and_restores_an_organisations_listing() {
    let w = world().await;

    let no_reason = reason(
        w.conductors[2]
            .call_fallible::<_, Record>(&w.carol.zome("offers"), "remove_offer", json!({ "original_action_hash": w.offer, "reason": null }))
            .await,
    );
    refused(&no_reason, "needs a reason", "a coordinator removing someone else's listing without a reason");

    // The app refuses that before writing anything; validation's own reason rule is
    // checked past the coordinator in
    // `a_removal_by_someone_else_needs_a_reason_past_the_coordinator`.

    let removed: Record = w.conductors[2]
        .call(&w.carol.zome("offers"), "remove_offer", json!({ "original_action_hash": w.offer, "reason": "Out of date" }))
        .await;
    assert_eq!(offer_of(&removed).status, "Removed");
    w.sync().await;

    let listed: Vec<Record> = w.conductors[0].call(&w.alice.zome("offers"), "get_organization_offers", w.org.clone()).await;
    assert!(listed.is_empty(), "a removed listing leaves the organisation's list");
    let active: Vec<Record> = w.conductors[0].call(&w.alice.zome("offers"), "get_active_offers", ()).await;
    assert!(active.is_empty(), "and the active list");

    // A removed listing takes no edit, even from its creator.
    let latest = w.latest(3, &w.mallory).await;
    let creator_edit = reason(
        w.conductors[1]
            .call_fallible::<_, Record>(
                &w.bob.zome("offers"),
                "update_offer",
                json!({
                    "original_action_hash": w.offer,
                    "previous_action_hash": latest.action_address(),
                    "updated_offer": sample_offer("Edited while removed", w.service_type.clone(), w.fpf.clone()).offer,
                    "service_type_hash": w.service_type,
                    "medium_of_exchange_hashes": [w.fpf],
                }),
            )
            .await,
    );
    refused(&creator_edit, "restore it before changing it", "editing a removed listing");

    // Bob, its creator, cannot undo Carol's removal.
    let undo = reason(
        w.conductors[1]
            .call_fallible::<_, Record>(&w.bob.zome("offers"), "restore_offer", json!({ "original_action_hash": w.offer, "reason": "Mine" }))
            .await,
    );
    refused(&undo, "restored only by someone who could remove it", "a creator undoing a coordinator's removal");

    let restored: Record = w.conductors[2]
        .call(&w.carol.zome("offers"), "restore_offer", json!({ "original_action_hash": w.offer, "reason": "Brought up to date" }))
        .await;
    assert_eq!(offer_of(&restored).status, "Active");
    w.sync().await;

    // Past the coordinator: Mallory removes Alice's personal listing with her member grant.
    let alices: Record = w.conductors[0]
        .call(&w.alice.zome("offers"), "create_offer", sample_offer("Alice's", w.service_type.clone(), w.fpf.clone()))
        .await;
    w.sync().await;
    let mut removal = offer_of(&alices);
    removal.status = "Removed".into();
    removal.status_reason = Some("Because I can".into());
    removal.grant = Some(grant_for(&w.conductors[3], &w.mallory, "member", None).await);
    let forged = forge_update(&w.conductors[3], &w.mallory, alices.action_address(), removal).await;
    refused(&forged, "Removing or restoring an offer someone else posted is a role act", "a member removing someone else's listing");
}

/// An organisation's people stand for its listing in an exchange: Mallory proposes to
/// Bob, the poster; Carol, the other coordinator, accepts and marks the organisation's
/// side done; the exchange completes. Past the coordinator, a member who is not
/// standing for the listing cannot answer for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_coordinator_carries_an_exchange_on_the_organisations_listing() {
    let w = world().await;

    let interest: Record = w.conductors[3]
        .call(&w.mallory.zome("exchanges"), "create_interest", json!({ "listing": w.offer, "listing_type": "Offer" }))
        .await;
    w.sync().await;
    let agreement: Record = w.conductors[3]
        .call(
            &w.mallory.zome("exchanges"),
            "create_agreement",
            json!({
                "listing": w.offer,
                "listing_type": "Offer",
                "interest": interest.action_address(),
                "primary": { "direction": "Provide", "resource_conforms_to": "Web design", "resource_kind": "Service", "quantity": { "value": "2", "unit": "h" } },
                "reciprocal": { "direction": "Receive", "resource_conforms_to": "", "resource_kind": "Gift", "quantity": null },
                "medium": "Free/Pay it Forward",
                "medium_hash": w.fpf,
                "terms": "Two hours, agreed by phone.",
                "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
            }),
        )
        .await;
    let agreement = agreement.action_address().clone();
    w.sync().await;

    // Past the coordinator: Mallory, the proposer, answers for the organisation with
    // her member grant.
    let forged = forge_entry(
        &w.conductors[3],
        &w.mallory,
        "exchanges_integrity",
        2, // EntryTypes::Response
        ForgedResponse {
            agreement: agreement.clone(),
            accepted: true,
            note: "Accepted for them".into(),
            listing_grant: Some(grant_for(&w.conductors[3], &w.mallory, "member", None).await),
        },
    )
    .await;
    refused(&forged, "only the counterparty responds to an agreement", "a member answering for an organisation's listing");

    // Carol accepts for the organisation, in Bob's place.
    let _: Record = w.conductors[2]
        .call(&w.carol.zome("exchanges"), "respond_to_agreement", json!({ "agreement": agreement, "accepted": true, "note": "Yes, for Bob's" }))
        .await;
    w.sync().await;
    let _: Record = w.conductors[3].call(&w.mallory.zome("exchanges"), "complete_agreement", agreement.clone()).await;
    let _: Record = w.conductors[2].call(&w.carol.zome("exchanges"), "complete_agreement", agreement.clone()).await;
    w.sync().await;

    let ex: Exchange = w.conductors[1].call(&w.bob.zome("exchanges"), "get_exchange", agreement.clone()).await;
    assert_eq!(ex.status, "Complete", "the organisation's side was done by Carol, and counts");

    // Bob cannot mark it done again: his side is already done.
    let again = reason(w.conductors[1].call_fallible::<_, Record>(&w.bob.zome("exchanges"), "complete_agreement", agreement).await);
    refused(&again, "your side has already marked this exchange done", "a second completion for the same side");
}

/// The rest of a listing's step 3 rules, past the coordinator: an organisation grant
/// needs an organisation, the organisation is a real one, a listing cannot start
/// removed, a status reason has a limit, and removing changes nothing but the status.
/// **To make one go red:** remove its rule in `utils/src/listing_authority.rs` (the
/// stewarding mutation legs do this).
#[tokio::test(flavor = "multi_thread")]
async fn a_listings_organisation_and_status_are_checked_past_the_coordinator() {
    let w = world().await;
    let template = offer_of(&w.latest(3, &w.mallory).await);
    let member = grant_for(&w.conductors[3], &w.mallory, "member", None).await;
    let hers = user_of(&w.conductors[3], &w.mallory).await;
    let mut fresh = template.clone();
    fresh.grant = Some(member.clone());
    fresh.organization = None;
    fresh.organization_grant = None;
    fresh.status = "Active".into();
    fresh.status_reason = None;

    let mut grant_alone = fresh.clone();
    grant_alone.organization_grant = Some(member.clone());
    let forged = forge_entry(&w.conductors[3], &w.mallory, "offers_integrity", 0, grant_alone).await;
    refused(&forged, "organisation grant needs an organisation", "an organisation grant with no organisation");

    let mut not_an_org = fresh.clone();
    not_an_org.organization = Some(hers);
    not_an_org.organization_grant = Some(member.clone());
    let forged = forge_entry(&w.conductors[3], &w.mallory, "offers_integrity", 0, not_an_org).await;
    refused(&forged, "must be the original record of an organisation", "a listing naming a profile as its organisation");

    let mut born_removed = fresh.clone();
    born_removed.status = "Removed".into();
    born_removed.status_reason = Some("never live".into());
    let forged = forge_entry(&w.conductors[3], &w.mallory, "offers_integrity", 0, born_removed).await;
    refused(&forged, "cannot start removed", "a listing posted already removed");

    let mut long_reason = fresh.clone();
    long_reason.status_reason = Some("x".repeat(501));
    let forged = forge_entry(&w.conductors[3], &w.mallory, "offers_integrity", 0, long_reason).await;
    refused(&forged, "status reason cannot exceed 500 bytes", "a status reason over the limit");

    // Her own listing: removing it may give a reason, but changes nothing else.
    let mine: Record = w.conductors[3]
        .call(&w.mallory.zome("offers"), "create_offer", sample_offer("Mallory's own", w.service_type.clone(), w.fpf.clone()))
        .await;
    w.sync().await;
    let mut removed_and_renamed = offer_of(&mine);
    removed_and_renamed.status = "Removed".into();
    removed_and_renamed.title = "Renamed on the way out".into();
    removed_and_renamed.grant = None; // a creator's change carries no grant, as the app sends it
    let forged = forge_update(&w.conductors[3], &w.mallory, mine.action_address(), removed_and_renamed).await;
    refused(&forged, "changes its status and nothing else", "a removal that also renames the listing");
}

/// Mallory's own personal offer, edited once through the app: its root and her revision.
async fn mallorys_edited_offer(w: &World) -> (ActionHash, ActionHash) {
    let mine: Record = w.conductors[3]
        .call(&w.mallory.zome("offers"), "create_offer", sample_offer("Mallory's", w.service_type.clone(), w.fpf.clone()))
        .await;
    let root = mine.action_address().clone();
    w.sync().await;
    let edited = sample_offer("Mallory's, edited", w.service_type.clone(), w.fpf.clone()).offer;
    let revision: Record = w.conductors[3]
        .call(
            &w.mallory.zome("offers"),
            "update_offer",
            json!({
                "original_action_hash": root,
                "previous_action_hash": root,
                "updated_offer": edited,
                "service_type_hash": w.service_type,
                "medium_of_exchange_hashes": [w.fpf],
            }),
        )
        .await;
    w.sync().await;
    (root, revision.action_address().clone())
}

async fn status_of(w: &World, root: &ActionHash) -> FullOffer {
    let latest: Option<Record> = w.conductors[0]
        .call(&w.alice.zome("offers"), "get_latest_offer_record", root.clone())
        .await;
    offer_of(&latest.expect("the offer reads"))
}

async fn forge_offer_updates_link(w: &World, base: &ActionHash, target: &ActionHash) -> Result<ActionHash, String> {
    const OFFER_UPDATES: u8 = 0; // LinkTypes::OfferUpdates in offers_integrity
    let zome = zome_index(&w.conductors[3], &w.mallory, "offers_integrity").await;
    reason(
        w.conductors[3]
            .call_fallible::<_, ActionHash>(
                &w.mallory.zome("forge"),
                "forge_link",
                json!({
                    "base": AnyLinkableHash::from(base.clone()),
                    "target": AnyLinkableHash::from(target.clone()),
                    "zome_index": zome,
                    "link_type": OFFER_UPDATES,
                    "tag": Vec::<u8>::new(),
                }),
            )
            .await,
    )
}

/// A listing shows its newest revision whose author counted when they wrote it
/// (ruling 61). Mallory posts an offer; Alice suspends her; past the app she edits it,
/// which validation cannot refuse (it sees no status), and links the edit as the
/// coordinator would. Readers still show the offer as she posted it.
///
/// **To make this go red:** let `revision_counts` (`utils/src/listing_authority.rs`)
/// pass every revision: the edit is shown.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_by_a_suspended_author_is_not_shown() {
    let w = world().await;
    let mine: Record = w.conductors[3]
        .call(&w.mallory.zome("offers"), "create_offer", sample_offer("Mallory's own", w.service_type.clone(), w.fpf.clone()))
        .await;
    let root = mine.action_address().clone();
    w.sync().await;

    let mallory_user = user_of(&w.conductors[3], &w.mallory).await;
    suspend_entity(&w.conductors[0], &w.alice, ENTITY_USERS, mallory_user, "Under review").await;
    w.sync().await;

    let mut edited = offer_of(&mine);
    edited.title = "Edited while suspended".into();
    edited.grant = None; // a creator's change carries no grant, as the app sends it
    let forged = forge_update(&w.conductors[3], &w.mallory, &root, edited).await.expect("validation sees no status, so her edit is written");
    forge_offer_updates_link(&w, &root, &forged).await.expect("and its update link");
    w.sync().await;
    assert_eq!(status_of(&w, &root).await.title, "Mallory's own", "an edit written while its author was suspended is not shown");
}

/// A removal stands until a restore follows it. Validation sees only the revision an
/// update replaces, not which revision is latest, so after Alice removes Mallory's
/// listing Mallory could try to bring it back without a restore. Editing the removal
/// itself is refused; the two ways around it are not:
/// - by linking her listing again to her own earlier revision (valid: she wrote it);
/// - by branching an edit from that earlier revision, and linking it (valid: it
///   replaces an active revision she created).
///
/// Readers take a removal no update follows over any newer revision, so the listing
/// reads removed after both. The update link itself must point at a real revision of
/// that listing: not at the listing's own original, nor at another listing's revision.
/// Alice's restore, a real one, brings it back.
///
/// **To make it go red:** have `latest_revision` in `utils/src/listing_authority.rs`
/// skip the standing removal (the listing reads active after either forgery); drop
/// the `ChangeWhileRemoved` check in the same file (the edit of the removal is
/// written); or drop `check_update_link` from `OfferUpdates` (the last two links are
/// written).
#[tokio::test(flavor = "multi_thread")]
async fn a_removal_stands_until_a_restore_follows_it() {
    let w = world().await;
    let (root, revision) = mallorys_edited_offer(&w).await;
    let (other_root, other_revision) = mallorys_edited_offer(&w).await;

    let _: Record = w.conductors[0]
        .call(&w.alice.zome("offers"), "remove_offer", json!({ "original_action_hash": root, "reason": "Spam" }))
        .await;
    w.sync().await;
    assert_eq!(status_of(&w, &root).await.status, "Removed", "Alice removes Mallory's listing");

    // An edit of the removal itself: refused, a removed listing takes no change but a
    // restore (and her restore would be refused too: Alice removed it).
    let removal: Option<Record> = w.conductors[3]
        .call(&w.mallory.zome("offers"), "get_latest_offer_record", root.clone())
        .await;
    let removal = removal.expect("the removal reads");
    let mut edited = offer_of(&removal);
    edited.title = "Edited while removed".into();
    edited.grant = None; // not the removal's grant, which is Alice's
    let edited = forge_update(&w.conductors[3], &w.mallory, removal.action_address(), edited).await;
    refused(&edited, "takes no change but a restore to active", "an edit of a removed listing past the coordinator");

    // Linked again to her own earlier revision: written, and the listing stays removed.
    forge_offer_updates_link(&w, &root, &revision)
        .await
        .expect("a link to a revision of her own listing, by its author, is valid");
    w.sync().await;
    assert_eq!(status_of(&w, &root).await.status, "Removed", "a link to an older revision does not undo a removal");

    // An edit branched from that earlier revision, linked: written, and still removed.
    let mut branch = offer_of(&must_record(&w, &revision).await);
    branch.title = "Back, without a restore".into();
    let branch = forge_update(&w.conductors[3], &w.mallory, &revision, branch)
        .await
        .expect("an update of an active revision she created is valid");
    forge_offer_updates_link(&w, &root, &branch).await.expect("and so is its link");
    w.sync().await;
    let read = status_of(&w, &root).await;
    assert_eq!(read.status, "Removed", "a branch from an older revision does not undo a removal");
    assert_ne!(read.title, "Back, without a restore", "nor does it show the branch");

    // The update link must point at a revision of that listing.
    let at_itself = forge_offer_updates_link(&w, &root, &root).await;
    refused(&at_itself, "OfferUpdates link points at an update of an offer", "an OfferUpdates link to the listing's own original");
    let at_another = forge_offer_updates_link(&w, &root, &other_revision).await;
    refused(&at_another, "OfferUpdates link points at an update of the record it starts at", "an OfferUpdates link to another listing's revision");
    let _ = other_root;

    // A real restore brings it back.
    let _: Record = w.conductors[0]
        .call(&w.alice.zome("offers"), "restore_offer", json!({ "original_action_hash": root, "reason": "Not spam after all" }))
        .await;
    w.sync().await;
    assert_eq!(status_of(&w, &root).await.status, "Active", "a restore follows the removal, so it no longer stands");
}

/// A restore that does not count does not answer a removal. Mallory, an
/// administrator, posts and edits an offer, then withdraws it herself. Alice removes
/// her as an administrator, which revokes her admin grant. Past the app, Mallory
/// restores her listing carrying that grant: a creator may restore her own removal
/// and may carry a moderation grant, and validation cannot see the revocation, so it
/// is written. It counts for nothing (ruling 61). She then branches an edit from her
/// revision before the removal and links it, which is valid and counts. The listing
/// still reads removed: only a restore that counted ends a removal's standing.
///
/// This exercises the read rule. Mallory could have restored honestly with no grant;
/// the attack it closes needs two people (a revoked moderator restores a moderator's
/// removal, and the poster branches), and this harness has one modified client.
///
/// **To make it go red:** in `unanswered_removal` (`utils/src/listing_authority.rs`),
/// treat any update as answering the removal: the branch reads as the latest and the
/// listing reads active.
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_that_does_not_count_leaves_the_removal_standing() {
    let w = world().await;
    let (root, revision) = mallorys_edited_offer(&w).await;
    let mallory_user = user_of(&w.conductors[3], &w.mallory).await;
    let everyone = [&w.alice, &w.bob, &w.carol, &w.mallory];
    invite_administrator((&w.conductors[0], &w.alice), &mallory_user, (&w.conductors[3], &w.mallory), &everyone).await;
    let admin_grant = grant_for(&w.conductors[3], &w.mallory, "admin", None).await;

    let _: Record = w.conductors[3]
        .call(&w.mallory.zome("offers"), "remove_offer", json!({ "original_action_hash": root, "reason": null }))
        .await;
    let _: bool = w.conductors[0]
        .call(
            &w.alice.zome("administration"),
            "remove_administrator",
            EntityActionHashAgents {
                entity: ENTITY_NETWORK.to_string(),
                entity_original_action_hash: mallory_user.clone(),
                agent_pubkeys: vec![w.mallory.agent_pubkey().clone()],
            },
        )
        .await;
    w.sync().await;
    assert_eq!(status_of(&w, &root).await.status, "Removed", "Mallory withdraws her listing");

    // The restore, on her revoked admin grant: written, and not shown.
    let removal: Option<Record> = w.conductors[3]
        .call(&w.mallory.zome("offers"), "get_latest_offer_record", root.clone())
        .await;
    let removal = removal.expect("the removal reads");
    let mut restore = offer_of(&removal);
    restore.status = "Active".into();
    restore.status_reason = None;
    restore.grant = Some(admin_grant);
    let restore = forge_update(&w.conductors[3], &w.mallory, removal.action_address(), restore)
        .await
        .expect("her own removal is hers to restore, and validation cannot see the revocation");
    forge_offer_updates_link(&w, &root, &restore).await.expect("and its update link");
    w.sync().await;
    assert_eq!(status_of(&w, &root).await.status, "Removed", "a restore that does not count is not shown");

    // A branch from before the removal, linked: written, and the removal still stands.
    let mut branch = offer_of(&must_record(&w, &revision).await);
    branch.title = "Back, with a restore that does not count".into();
    let branch = forge_update(&w.conductors[3], &w.mallory, &revision, branch)
        .await
        .expect("an update of an active revision she created is valid");
    forge_offer_updates_link(&w, &root, &branch).await.expect("and so is its link");
    w.sync().await;
    let read = status_of(&w, &root).await;
    assert_eq!(read.status, "Removed", "the removal stands: no restore that counted follows it");
    assert_ne!(read.title, "Back, with a restore that does not count", "and the branch is not shown");
}

async fn must_record(w: &World, hash: &ActionHash) -> Record {
    let record: Option<Record> = w.conductors[3]
        .call(&w.mallory.zome("offers"), "get_offer", hash.clone())
        .await;
    record.expect("the revision reads")
}

/// A listing its creator removed is theirs to bring back: an administrator, who could
/// restore a removal by someone else, cannot restore it; its creator can.
///
/// **To make it go red:** drop the `OwnRemovalRestoredByOther` check in
/// `utils/src/listing_authority.rs` (Alice's restore is written).
#[tokio::test(flavor = "multi_thread")]
async fn a_listing_its_creator_removed_is_restored_only_by_its_creator() {
    let w = world().await;
    let (root, _) = mallorys_edited_offer(&w).await;
    let _: Record = w.conductors[3]
        .call(&w.mallory.zome("offers"), "remove_offer", json!({ "original_action_hash": root, "reason": null }))
        .await;
    w.sync().await;
    assert_eq!(status_of(&w, &root).await.status, "Removed", "Mallory withdraws her own listing");

    let by_alice = reason(
        w.conductors[0]
            .call_fallible::<_, Record>(
                &w.alice.zome("offers"),
                "restore_offer",
                json!({ "original_action_hash": root, "reason": "Putting it back" }),
            )
            .await,
    );
    refused(&by_alice, "its creator removed is restored only by its creator", "an administrator restoring a listing its creator removed");

    let _: Record = w.conductors[3]
        .call(&w.mallory.zome("offers"), "restore_offer", json!({ "original_action_hash": root, "reason": null }))
        .await;
    w.sync().await;
    assert_eq!(status_of(&w, &root).await.status, "Active", "its creator restores it");
}

/// A listing a moderator took down stays down until a moderator puts it back: Alice,
/// an administrator, removes Bob's organisation listing; Carol, its coordinator, who
/// could restore her own coordinators' removals, cannot restore Alice's; Alice can.
///
/// **To make it go red:** drop the `ModeratorRemovalRestoredByOther` check in
/// `utils/src/listing_authority.rs` (Carol's restore is written).
#[tokio::test(flavor = "multi_thread")]
async fn a_listing_a_moderator_removed_is_restored_only_by_a_moderator() {
    let w = world().await;
    let _: Record = w.conductors[0]
        .call(&w.alice.zome("offers"), "remove_offer", json!({ "original_action_hash": w.offer, "reason": "Breaks the network's rules" }))
        .await;
    w.sync().await;
    assert_eq!(offer_of(&w.latest(2, &w.carol).await).status, "Removed", "a moderator takes it down");

    let by_carol = reason(
        w.conductors[2]
            .call_fallible::<_, Record>(
                &w.carol.zome("offers"),
                "restore_offer",
                json!({ "original_action_hash": w.offer, "reason": "We disagree" }),
            )
            .await,
    );
    refused(&by_carol, "a moderator removed is restored only by a moderator", "a coordinator restoring a moderator's removal");

    let _: Record = w.conductors[0]
        .call(&w.alice.zome("offers"), "restore_offer", json!({ "original_action_hash": w.offer, "reason": "Reviewed and fine" }))
        .await;
    w.sync().await;
    assert_eq!(offer_of(&w.latest(2, &w.carol).await).status, "Active", "a moderator puts it back");
}

/// A listing's own links are never tombstoned, its creator's included: the listing is
/// removed, never deleted, so whose it is and the lists it is on stay. A tombstone of
/// Mallory's own `OfferCreator` link is refused, and `get_offer_creator` still finds her;
/// so is one of her own `RequestCreator` link.
///
/// **To make it go red:** set `OfferCreator`'s tombstone rule back to `Author` in
/// `offers_integrity/src/links.rs`, or `RequestCreator`'s in `requests_integrity`.
#[tokio::test(flavor = "multi_thread")]
async fn a_listings_own_links_are_never_tombstoned() {
    const OFFER_CREATOR: u8 = 6; // LinkTypes::OfferCreator in offers_integrity
    let w = world().await;
    let (root, _) = mallorys_edited_offer(&w).await;
    let zome = zome_index(&w.conductors[3], &w.mallory, "offers_integrity").await;
    let links: Vec<Link> = w.conductors[3]
        .call(
            &w.mallory.zome("forge"),
            "forge_get_links",
            json!({ "base": AnyLinkableHash::from(root.clone()), "zome_index": zome, "link_type": OFFER_CREATOR }),
        )
        .await;
    let own = links.first().expect("her OfferCreator link").create_link_hash.clone();
    let tombstone = reason(
        w.conductors[3]
            .call_fallible::<_, ActionHash>(&w.mallory.zome("forge"), "forge_delete_link", own)
            .await,
    );
    refused(&tombstone, "never tombstoned", "a tombstone of her own OfferCreator link");

    let creator: Option<ActionHash> = w.conductors[0]
        .call(&w.alice.zome("offers"), "get_offer_creator", root)
        .await;
    assert!(creator.is_some(), "the listing's creator still reads");

    const REQUEST_CREATOR: u8 = 6; // LinkTypes::RequestCreator in requests_integrity
    let request: Record = w.conductors[3]
        .call(&w.mallory.zome("requests"), "create_request", sample_request("Mallory's need", w.service_type.clone(), w.fpf.clone()))
        .await;
    w.sync().await;
    let zome = zome_index(&w.conductors[3], &w.mallory, "requests_integrity").await;
    let links: Vec<Link> = w.conductors[3]
        .call(
            &w.mallory.zome("forge"),
            "forge_get_links",
            json!({ "base": AnyLinkableHash::from(request.action_address().clone()), "zome_index": zome, "link_type": REQUEST_CREATOR }),
        )
        .await;
    let own = links.first().expect("her RequestCreator link").create_link_hash.clone();
    let tombstone = reason(
        w.conductors[3]
            .call_fallible::<_, ActionHash>(&w.mallory.zome("forge"), "forge_delete_link", own)
            .await,
    );
    refused(&tombstone, "never tombstoned", "a tombstone of her own RequestCreator link");
}

/// Alice's proposal on Bob's organisation listing, sent to Bob.
async fn alices_proposal(w: &World) -> Record {
    let interest: Record = w.conductors[0]
        .call(&w.alice.zome("exchanges"), "create_interest", json!({ "listing": w.offer, "listing_type": "Offer" }))
        .await;
    w.sync().await;
    let agreement: Record = w.conductors[0]
        .call(
            &w.alice.zome("exchanges"),
            "create_agreement",
            json!({
                "listing": w.offer,
                "listing_type": "Offer",
                "interest": interest.action_address(),
                "primary": { "direction": "Provide", "resource_conforms_to": "Web design", "resource_kind": "Service", "quantity": { "value": "2", "unit": "h" } },
                "reciprocal": { "direction": "Receive", "resource_conforms_to": "", "resource_kind": "Gift", "quantity": null },
                "medium": "Free/Pay it Forward",
                "medium_hash": w.fpf,
                "terms": "Two hours, agreed by phone.",
                "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
            }),
        )
        .await;
    w.sync().await;
    agreement
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ForgedCountering {
    agreement: ActionHash,
    decline: ActionHash,
}

/// The exchanges integrity zome's `Agreement`, field for field; the terms are carried
/// through unread.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ForgedAgreement {
    listing: ActionHash,
    listing_type: serde_json::Value,
    interest: ActionHash,
    counterparty: ActionHash,
    provider: ActionHash,
    receiver: ActionHash,
    primary: serde_json::Value,
    reciprocal: serde_json::Value,
    medium: String,
    medium_hash: ActionHash,
    reciprocal_offer: Option<ActionHash>,
    /// The revisions the agreement relies on (#687 review, points 3 and 4).
    #[serde(default)]
    medium_revision: Option<ActionHash>,
    #[serde(default)]
    reciprocal_offer_revision: Option<ActionHash>,
    #[serde(default)]
    listing_revision: Option<ActionHash>,
    terms: String,
    delivery_timeframe: serde_json::Value,
    counters: Option<ForgedCountering>,
    grant: Option<ActionHash>,
    listing_grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(ForgedAgreement);

fn agreement_of(record: &Record) -> ForgedAgreement {
    record.entry().to_app_option().unwrap().expect("an agreement")
}

/// A proposal sent to an organisation's listing may be countered by anyone standing for
/// it, and by nobody else. Alice proposes to Bob; Carol, the other coordinator, counters
/// through the app, and the counter goes to Alice. Mallory, outside the organisation,
/// writes a counter of the same proposal naming her member grant as if she stood for
/// the listing; it is refused as written by someone who is not a party.
///
/// **To make it go red:** in `exchanges_integrity`'s `validate_agreement`, let a counter
/// from any author through (drop `stands_for_listing` from the counter arm): Mallory's
/// counter is then refused only later, for another reason, so the reason checked here
/// fails. Or make that `stands_for_listing` false: Carol's counter is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_stand_in_counters_a_proposal_sent_to_the_listing_and_nobody_else_does() {
    const AGREEMENT: u8 = 1;
    let w = world().await;
    let proposal = alices_proposal(&w).await;
    let original = proposal.action_address().clone();
    let alice_user = user_of(&w.conductors[0], &w.alice).await;

    let counter: Record = w.conductors[2]
        .call(
            &w.carol.zome("exchanges"),
            "counter_agreement",
            json!({
                "agreement": original,
                "primary_quantity": { "value": "3", "unit": "h" },
                "reciprocal_quantity": null,
                "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
            }),
        )
        .await;
    let countered = agreement_of(&counter);
    assert_eq!(countered.counters.as_ref().map(|c| c.agreement.clone()), Some(original.clone()), "Carol's counter answers Alice's proposal");
    assert_eq!(countered.counterparty, alice_user, "and goes to Alice");
    w.sync().await;

    let mut forged = agreement_of(&proposal);
    let member = Some(grant_for(&w.conductors[3], &w.mallory, "member", None).await);
    forged.counterparty = alice_user;
    forged.counters = Some(ForgedCountering { agreement: original.clone(), decline: original });
    forged.grant = member.clone();
    forged.listing_grant = member;
    let by_mallory = forge_entry(&w.conductors[3], &w.mallory, "exchanges_integrity", AGREEMENT, forged).await;
    refused(
        &by_mallory,
        "agreement author is neither the listing author nor the interested member",
        "a counter by someone not standing for the listing",
    );
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ForgedCompletion {
    agreement: ActionHash,
    listing_grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(ForgedCompletion);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ForgedReview {
    agreement: ActionHash,
    rating: u8,
    on_time: bool,
    as_agreed: bool,
    comment: String,
    listing_grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(ForgedReview);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ForgedCancellation {
    agreement: ActionHash,
    note: String,
    listing_grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(ForgedCancellation);

/// Only a party, or someone holding ManageListings for an organisation's listing, writes
/// a completion, a review or a cancellation for an exchange. Alice proposes on Bob's
/// organisation listing; Mallory, outside both the agreement and the organisation,
/// writes each of the three naming her member grant as if she stood for the listing.
/// All three are refused. (A counter by someone not standing for the listing:
/// `a_stand_in_counters_a_proposal_sent_to_the_listing_and_nobody_else_does`.)
///
/// **To make it go red:** have `stands_for_listing` in `exchanges_integrity` accept any
/// grant (the three are written).
#[tokio::test(flavor = "multi_thread")]
async fn only_a_party_or_a_stand_in_completes_reviews_or_cancels() {
    const COMPLETION: u8 = 3;
    const REVIEW: u8 = 4;
    const CANCELLATION: u8 = 5;
    let w = world().await;
    let agreement = alices_proposal(&w).await.action_address().clone();
    let member = Some(grant_for(&w.conductors[3], &w.mallory, "member", None).await);

    let completion = forge_entry(
        &w.conductors[3],
        &w.mallory,
        "exchanges_integrity",
        COMPLETION,
        ForgedCompletion { agreement: agreement.clone(), listing_grant: member.clone() },
    )
    .await;
    refused(&completion, "only a party to the agreement writes a completion", "a completion by someone not standing for the listing");

    let review = forge_entry(
        &w.conductors[3],
        &w.mallory,
        "exchanges_integrity",
        REVIEW,
        ForgedReview {
            agreement: agreement.clone(),
            rating: 5,
            on_time: true,
            as_agreed: true,
            comment: "Great, for them".into(),
            listing_grant: member.clone(),
        },
    )
    .await;
    refused(&review, "only a party to the agreement writes a review", "a review by someone not standing for the listing");

    let cancellation = forge_entry(
        &w.conductors[3],
        &w.mallory,
        "exchanges_integrity",
        CANCELLATION,
        ForgedCancellation { agreement, note: "Off, for them".into(), listing_grant: member },
    )
    .await;
    refused(&cancellation, "only a party to the agreement writes a cancellation", "a cancellation by someone not standing for the listing");
}

/// A proposal by `cell` (on conductor `i`) on Bob's organisation listing, from an
/// interest it registers first. Returns the proposal.
async fn proposal_by(w: &World, i: usize, cell: &SweetCell) -> Record {
    let interest: Record = w.conductors[i]
        .call(&cell.zome("exchanges"), "create_interest", json!({ "listing": w.offer, "listing_type": "Offer" }))
        .await;
    w.sync().await;
    let agreement: Record = w.conductors[i]
        .call(&cell.zome("exchanges"), "create_agreement", proposal_input(w, interest.action_address()))
        .await;
    w.sync().await;
    agreement
}

fn proposal_input(w: &World, interest: &ActionHash) -> serde_json::Value {
    json!({
        "listing": w.offer,
        "listing_type": "Offer",
        "interest": interest,
        "primary": { "direction": "Provide", "resource_conforms_to": "Web design", "resource_kind": "Service", "quantity": { "value": "2", "unit": "h" } },
        "reciprocal": { "direction": "Receive", "resource_conforms_to": "", "resource_kind": "Gift", "quantity": null },
        "medium": "Free/Pay it Forward",
        "medium_hash": w.fpf,
        "terms": "Two hours, agreed by phone.",
        "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
    })
}

/// An active list links each listing's original record, never a revision. Readers take
/// the latest revision from the original; from a revision they find no update links, so
/// a list link naming an earlier active revision would bring a removed listing back
/// into the public list. Mallory, with a modified client, links the active list to a
/// revision of her own offer and of her own request: both are refused. Her link to the
/// original, written by the app when she posted, stands.
///
/// **To make this go red:** in `offers_integrity`'s link specs, let `ActiveOffers`
/// name any record again (`End::Original` back to `End::Record`): the offer link is
/// written. The same for `ActiveRequests` in `requests_integrity`.
#[tokio::test(flavor = "multi_thread")]
async fn an_active_list_links_the_original_never_a_revision() {
    const ACTIVE_OFFERS: u8 = 2; // LinkTypes::ActiveOffers in offers_integrity
    const ACTIVE_REQUESTS: u8 = 2; // LinkTypes::ActiveRequests in requests_integrity
    let w = world().await;
    let (_, offer_revision) = mallorys_edited_offer(&w).await;

    let mine: Record = w.conductors[3]
        .call(&w.mallory.zome("requests"), "create_request", sample_request("Mallory's need", w.service_type.clone(), w.fpf.clone()))
        .await;
    let request_root = mine.action_address().clone();
    w.sync().await;
    let edited = sample_request("Mallory's need, edited", w.service_type.clone(), w.fpf.clone()).request;
    let request_revision: Record = w.conductors[3]
        .call(
            &w.mallory.zome("requests"),
            "update_request",
            json!({
                "original_action_hash": request_root,
                "previous_action_hash": request_root,
                "updated_request": edited,
                "service_type_hash": w.service_type,
                "medium_of_exchange_hashes": [w.fpf],
            }),
        )
        .await;
    let request_revision = request_revision.action_address().clone();
    w.sync().await;

    for (zome, path, link_type, revision, what) in [
        ("offers_integrity", "offers.active", ACTIVE_OFFERS, offer_revision, "an active-offers link to a revision"),
        ("requests_integrity", "requests.active", ACTIVE_REQUESTS, request_revision, "an active-requests link to a revision"),
    ] {
        // The bucket of the revision's own week, so only the original-record rule stands
        // in the way (#626).
        let written: Option<Record> = w.conductors[3].call(&w.mallory.zome("forge"), "forge_get", revision.clone()).await;
        let week = written.expect("her revision is on her chain").action().timestamp().as_micros().div_euclid(604_800_000_000);
        let base: EntryHash = w.conductors[3]
            .call(&w.mallory.zome("forge"), "forge_path_hash", format!("{path}.w{week}"))
            .await;
        let index = zome_index(&w.conductors[3], &w.mallory, zome).await;
        let forged = reason(
            w.conductors[3]
                .call_fallible::<_, ActionHash>(
                    &w.mallory.zome("forge"),
                    "forge_link",
                    json!({
                        "base": AnyLinkableHash::from(base),
                        "target": AnyLinkableHash::from(revision),
                        "zome_index": index,
                        "link_type": link_type,
                        "tag": Vec::<u8>::new(),
                    }),
                )
                .await,
        );
        refused(&forged, "must be an original record, not a revision", what);
    }
}

/// A profile's or an organisation's list of listings links the original, never a
/// revision, as the active lists do (Soushi's point for those, 28 and 30 December, on
/// #698; these four came from our own review): the list readers treat each link
/// target as a chain root, so a link to an earlier revision
/// would read as the latest and bring a removed listing back on a profile or the
/// organisation page. Mallory, made a coordinator of Bob's organisation, posts an offer
/// and a request for it and edits each, through the app; then, with a modified client,
/// links her profile and the organisation to each revision. Every link is refused.
///
/// **To make this go red:** set `UserOffers`, `OrganizationOffers`, `UserRequests` or
/// `OrganizationRequests` back to an `End::Record` target (offers and requests
/// integrity `links.rs`).
#[tokio::test(flavor = "multi_thread")]
async fn a_profile_or_organisation_list_links_the_original_never_a_revision() {
    const USER_OFFERS: u8 = 4; // LinkTypes::UserOffers in offers_integrity
    const ORGANIZATION_OFFERS: u8 = 5; // LinkTypes::OrganizationOffers in offers_integrity
    const USER_REQUESTS: u8 = 4; // LinkTypes::UserRequests in requests_integrity
    const ORGANIZATION_REQUESTS: u8 = 5; // LinkTypes::OrganizationRequests in requests_integrity
    let w = world().await;
    let all = [&w.alice, &w.bob, &w.carol, &w.mallory];
    let mallory_user = user_of(&w.conductors[3], &w.mallory).await;
    invite_and_accept(
        (&w.conductors[1], &w.bob),
        "users_organizations",
        "invite_coordinator_to_organization",
        json!({ "organization_original_action_hash": w.org, "user_original_action_hash": mallory_user }),
        (&w.conductors[3], &w.mallory),
        &all,
    )
    .await;
    w.sync().await;

    let mut offer = sample_offer("Mallory's, for Bob's", w.service_type.clone(), w.fpf.clone());
    offer.organization = Some(w.org.clone());
    let offer: Record = w.conductors[3].call(&w.mallory.zome("offers"), "create_offer", offer).await;
    let offer_root = offer.action_address().clone();
    let mut request = sample_request("Mallory's need, for Bob's", w.service_type.clone(), w.fpf.clone());
    request.organization = Some(w.org.clone());
    let request: Record = w.conductors[3].call(&w.mallory.zome("requests"), "create_request", request).await;
    let request_root = request.action_address().clone();
    w.sync().await;
    let offer_revision: Record = w.conductors[3]
        .call(
            &w.mallory.zome("offers"),
            "update_offer",
            json!({
                "original_action_hash": offer_root,
                "previous_action_hash": offer_root,
                "updated_offer": sample_offer("Mallory's, edited", w.service_type.clone(), w.fpf.clone()).offer,
                "service_type_hash": w.service_type,
                "medium_of_exchange_hashes": [w.fpf],
            }),
        )
        .await;
    let request_revision: Record = w.conductors[3]
        .call(
            &w.mallory.zome("requests"),
            "update_request",
            json!({
                "original_action_hash": request_root,
                "previous_action_hash": request_root,
                "updated_request": sample_request("Mallory's need, edited", w.service_type.clone(), w.fpf.clone()).request,
                "service_type_hash": w.service_type,
                "medium_of_exchange_hashes": [w.fpf],
            }),
        )
        .await;
    w.sync().await;
    let (offer_revision, request_revision) =
        (offer_revision.action_address().clone(), request_revision.action_address().clone());

    let offers = zome_index(&w.conductors[3], &w.mallory, "offers_integrity").await;
    let requests = zome_index(&w.conductors[3], &w.mallory, "requests_integrity").await;
    for (base, zome, link_type, revision, what) in [
        (AnyLinkableHash::from(mallory_user.clone()), offers, USER_OFFERS, &offer_revision, "a profile's offers link to a revision"),
        (AnyLinkableHash::from(w.org.clone()), offers, ORGANIZATION_OFFERS, &offer_revision, "an organisation's offers link to a revision"),
        (AnyLinkableHash::from(mallory_user.clone()), requests, USER_REQUESTS, &request_revision, "a profile's requests link to a revision"),
        (AnyLinkableHash::from(w.org.clone()), requests, ORGANIZATION_REQUESTS, &request_revision, "an organisation's requests link to a revision"),
    ] {
        let forged = reason(
            w.conductors[3]
                .call_fallible::<_, ActionHash>(
                    &w.mallory.zome("forge"),
                    "forge_link",
                    json!({
                        "base": base,
                        "target": AnyLinkableHash::from(revision.clone()),
                        "zome_index": zome,
                        "link_type": link_type,
                        "tag": Vec::<u8>::new(),
                    }),
                )
                .await,
        );
        refused(&forged, "must be an original record, not a revision", what);
    }
}

/// Someone standing for an organisation's listing does not answer a proposal about
/// their own interest. Mallory is made a coordinator of Bob's organisation, so she holds
/// ManageListings for its listing; she registers interest in it and proposes to Bob.
/// Answering her own proposal for the organisation, by responding or by countering, is
/// refused by the app, and past it, with her coordinator grant, by validation.
///
/// **To make this go red:** drop the `interest.user == *me` check from
/// `answering_grant` in the exchanges coordinator (the app's refusals are then
/// validation's, with another text); or drop the `ResponseToOwnProposal` check from
/// `validate_response` in `exchanges_integrity` (her forged answer is written).
#[tokio::test(flavor = "multi_thread")]
async fn a_stand_in_does_not_answer_a_proposal_about_their_own_interest() {
    const RESPONSE: u8 = 2; // EntryTypes::Response
    let w = world().await;
    let mallory_user = user_of(&w.conductors[3], &w.mallory).await;
    invite_and_accept(
        (&w.conductors[1], &w.bob),
        "users_organizations",
        "invite_coordinator_to_organization",
        json!({ "organization_original_action_hash": w.org, "user_original_action_hash": mallory_user }),
        (&w.conductors[3], &w.mallory),
        &[&w.alice, &w.bob, &w.carol, &w.mallory],
    )
    .await;
    w.sync().await;

    let proposal = proposal_by(&w, 3, &w.mallory).await;
    let agreement = proposal.action_address().clone();

    let through_the_app = reason(
        w.conductors[3]
            .call_fallible::<_, Record>(
                &w.mallory.zome("exchanges"),
                "respond_to_agreement",
                json!({ "agreement": agreement, "accepted": true, "note": "Yes, for Bob's" }),
            )
            .await,
    );
    refused(
        &through_the_app,
        "You proposed this: someone else answers for the listing",
        "the app, asked to answer one's own proposal for the organisation",
    );
    let countering = reason(
        w.conductors[3]
            .call_fallible::<_, Record>(
                &w.mallory.zome("exchanges"),
                "counter_agreement",
                json!({
                    "agreement": agreement,
                    "primary_quantity": { "value": "3", "unit": "h" },
                    "reciprocal_quantity": null,
                    "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
                }),
            )
            .await,
    );
    refused(
        &countering,
        "You proposed this: someone else answers for the listing",
        "the app, asked to counter one's own proposal for the organisation",
    );

    let coordinator = grant_for(&w.conductors[3], &w.mallory, "org_coordinator", Some(&w.org)).await;
    let forged = forge_entry(
        &w.conductors[3],
        &w.mallory,
        "exchanges_integrity",
        RESPONSE,
        ForgedResponse { agreement, accepted: true, note: "Yes, for Bob's".into(), listing_grant: Some(coordinator) },
    )
    .await;
    refused(
        &forged,
        "a member does not answer a proposal about their own interest",
        "an answer to one's own proposal, past the app, on a coordinator grant",
    );
}

/// A removed listing takes no new interest and no new proposal, and nothing open on it
/// is accepted. Mallory proposes on Bob's organisation listing and Carol registers
/// interest in it; then Bob removes it. A new interest is refused, Carol's proposal from
/// the interest she already holds is refused, and so is Bob's counter to Mallory's
/// proposal, since a counter is a new proposal. Bob cannot accept Mallory's open
/// proposal either (Sam, 30 December), but can decline it, which closes it.
///
/// **To make this go red:** drop `refuse_if_removed` from `create_interest` (Alice's
/// interest is written), from `create_agreement` (Carol's proposal is written), from
/// `counter_agreement` (Bob's counter is written), or from `respond_to_agreement`
/// (Bob's acceptance is written), in the exchanges coordinator.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_listing_takes_no_interest_and_no_proposal() {
    let w = world().await;
    let mallorys = proposal_by(&w, 3, &w.mallory).await;
    let interest: Record = w.conductors[2]
        .call(&w.carol.zome("exchanges"), "create_interest", json!({ "listing": w.offer, "listing_type": "Offer" }))
        .await;
    w.sync().await;
    let _: Record = w.conductors[1]
        .call(&w.bob.zome("offers"), "remove_offer", json!({ "original_action_hash": w.offer, "reason": null }))
        .await;
    w.sync().await;

    let alices = reason(
        w.conductors[0]
            .call_fallible::<_, Record>(
                &w.alice.zome("exchanges"),
                "create_interest",
                json!({ "listing": w.offer, "listing_type": "Offer" }),
            )
            .await,
    );
    refused(&alices, "This listing has been removed", "interest in a removed listing");

    let carols = reason(
        w.conductors[2]
            .call_fallible::<_, Record>(
                &w.carol.zome("exchanges"),
                "create_agreement",
                proposal_input(&w, interest.action_address()),
            )
            .await,
    );
    refused(&carols, "This listing has been removed", "a proposal on a removed listing");

    let bobs_counter = reason(
        w.conductors[1]
            .call_fallible::<_, Record>(
                &w.bob.zome("exchanges"),
                "counter_agreement",
                json!({
                    "agreement": mallorys.action_address(),
                    "primary_quantity": { "value": "3", "unit": "h" },
                    "reciprocal_quantity": null,
                    "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
                }),
            )
            .await,
    );
    refused(&bobs_counter, "This listing has been removed", "a counter on a removed listing");

    let bobs_yes = reason(
        w.conductors[1]
            .call_fallible::<_, Record>(
                &w.bob.zome("exchanges"),
                "respond_to_agreement",
                json!({ "agreement": mallorys.action_address(), "accepted": true, "note": "Yes" }),
            )
            .await,
    );
    refused(&bobs_yes, "This listing has been removed", "accepting a proposal on a removed listing");
    let bobs_no = reason(
        w.conductors[1]
            .call_fallible::<_, Record>(
                &w.bob.zome("exchanges"),
                "respond_to_agreement",
                json!({ "agreement": mallorys.action_address(), "accepted": false, "note": "Removed" }),
            )
            .await,
    );
    assert!(bobs_no.is_ok(), "an open proposal on a removed listing can still be declined: {bobs_no:?}");
}

/// Whether a list of offer records, none of them edited, holds the offer `root`.
fn lists(records: &[Record], root: &ActionHash) -> bool {
    records.iter().any(|r| r.action_address() == root)
}

async fn active_offers(w: &World) -> Vec<Record> {
    w.conductors[0].call(&w.alice.zome("offers"), "get_active_offers", ()).await
}

async fn service_type_offers(w: &World) -> Vec<Record> {
    w.conductors[0]
        .call(&w.alice.zome("service_types"), "get_offers_for_service_type", w.service_type.clone())
        .await
}

async fn suspend_the_organisation(w: &World) {
    suspend_entity(&w.conductors[0], &w.alice, ENTITY_ORGANIZATIONS, w.org.clone(), "Under review").await;
    w.sync().await;
}

async fn reinstate_the_organisation(w: &World) {
    accept_entity(&w.conductors[0], &w.alice, ENTITY_ORGANIZATIONS, w.org.clone()).await;
    w.sync().await;
}

/// A listing entry's status, all a reader of a request's status needs here.
#[derive(Debug, Serialize, Deserialize)]
struct StatusOnly {
    status: String,
}
holochain_serialized_bytes::holochain_serial!(StatusOnly);

/// The status of a request's latest counted revision.
async fn request_status_of(w: &World, root: &ActionHash) -> String {
    let record: Option<Record> = w.conductors[0].call(&w.alice.zome("requests"), "get_latest_request_record", root.clone()).await;
    let status: StatusOnly = record
        .expect("the request reads")
        .entry()
        .to_app_option()
        .expect("a request entry")
        .expect("with an entry");
    status.status
}

const PAUSED: &str = "This organisation is suspended or closed: its listings can only be removed";

/// While an organisation is suspended its listings leave the public lists (the active
/// and archived offers, the active requests, a service type's and a medium's offers),
/// and take no new interest; reinstating it brings them back.
///
/// **To make this go red:** drop `keep_public` from `get_active_offers`,
/// `get_archived_offers` or `get_active_requests` (that list keeps the listing), or
/// from `without_removed` in the service types or the mediums coordinator (that
/// catalogue keeps it), or drop the `revision_shown_publicly` check from
/// `refuse_if_removed` in the exchanges coordinator (Alice's interest is written).
#[tokio::test(flavor = "multi_thread")]
async fn a_suspended_organisations_listings_leave_the_lists_until_it_is_reinstated() {
    let w = world().await;
    let mut input = sample_offer("Bob's archived", w.service_type.clone(), w.fpf.clone());
    input.organization = Some(w.org.clone());
    let archived: Record = w.conductors[1].call(&w.bob.zome("offers"), "create_offer", input).await;
    let archived = archived.action_address().clone();
    w.sync().await;
    let _: bool = w.conductors[1].call(&w.bob.zome("offers"), "archive_offer", archived.clone()).await;
    let mut input = sample_request("Bob's org request", w.service_type.clone(), w.fpf.clone());
    input.organization = Some(w.org.clone());
    let request: Record = w.conductors[1].call(&w.bob.zome("requests"), "create_request", input).await;
    let request = request.action_address().clone();
    w.sync().await;
    assert!(lists(&active_offers(&w).await, &w.offer), "listed while the organisation is accepted");
    assert!(lists(&service_type_offers(&w).await, &w.offer), "and in its service type's list");
    assert!(lists(&medium_offers(&w).await, &w.offer), "and in its medium's list");
    assert!(archived_offers(&w).await.contains(&archived), "the archived one in the archived list");
    assert!(lists(&active_requests(&w).await, &request), "the request in the active requests");

    suspend_the_organisation(&w).await;
    assert!(!lists(&active_offers(&w).await, &w.offer), "not listed while the organisation is suspended");
    assert!(!lists(&service_type_offers(&w).await, &w.offer), "nor in its service type's list");
    assert!(!lists(&medium_offers(&w).await, &w.offer), "nor in its medium's list");
    assert!(!archived_offers(&w).await.contains(&archived), "nor the archived one in the archived list");
    assert!(!lists(&active_requests(&w).await, &request), "nor the request in the active requests");
    let interest = reason(
        w.conductors[0]
            .call_fallible::<_, Record>(&w.alice.zome("exchanges"), "create_interest", json!({ "listing": w.offer, "listing_type": "Offer" }))
            .await,
    );
    refused(&interest, PAUSED, "interest in a suspended organisation's listing");

    reinstate_the_organisation(&w).await;
    assert!(lists(&active_offers(&w).await, &w.offer), "listed again once the organisation is reinstated");
    assert!(lists(&service_type_offers(&w).await, &w.offer), "and in its service type's list again");
    assert!(lists(&medium_offers(&w).await, &w.offer), "and in its medium's list again");
    assert!(archived_offers(&w).await.contains(&archived), "the archived one back in the archived list");
    assert!(lists(&active_requests(&w).await, &request), "the request back in the active requests");
}

/// The chain root of a listing record: itself, or the original an update names.
fn utils_root(record: &Record) -> ActionHash {
    match &record.action().data {
        ActionData::Update(update) => update.original_action_address.clone(),
        _ => record.action_address().clone(),
    }
}

async fn archived_offers(w: &World) -> Vec<ActionHash> {
    let r: Vec<Record> = w.conductors[0].call(&w.alice.zome("offers"), "get_archived_offers", ()).await;
    r.iter().map(utils_root).collect()
}

async fn active_requests(w: &World) -> Vec<Record> {
    w.conductors[0].call(&w.alice.zome("requests"), "get_active_requests", ()).await
}

async fn medium_offers(w: &World) -> Vec<Record> {
    w.conductors[0]
        .call(&w.alice.zome("mediums_of_exchange"), "get_offers_for_medium_of_exchange", w.fpf.clone())
        .await
}

/// A closed organisation is out too. Bob closes his organisation. Its offer leaves a
/// member's profile as others see it, but stays in Bob's own list (My Listings), so he
/// can remove it. On the organisation's page, an administrator still sees it (as would
/// its coordinators and stewards), so it can be found and removed; Mallory, a member
/// outside it, does not.
///
/// **To make this go red:** in `utils/src/listing_authority.rs`, have `keep_for_viewer`
/// keep everything (Alice sees it on Bob's profile) or nothing for the owner (Bob does
/// not see it), or have `keep_for_organisation_page` treat everyone as an insider
/// (Mallory sees it) or no one (Alice does not).
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_organisations_listings_show_only_to_its_people() {
    let w = world().await;
    let bob_user = user_of(&w.conductors[1], &w.bob).await;
    let _: Record = w.conductors[1].call(&w.bob.zome("administration"), "close_organization", w.org.clone()).await;
    w.sync().await;

    let profile = |i: usize, cell: &SweetCell| {
        let (conductor, zome, user) = (&w.conductors[i], cell.zome("offers"), bob_user.clone());
        async move {
            let r: Vec<Record> = conductor.call(&zome, "get_user_active_offers", user).await;
            r
        }
    };
    assert!(!lists(&profile(0, &w.alice).await, &w.offer), "others do not see it on Bob's profile");
    assert!(lists(&profile(1, &w.bob).await, &w.offer), "Bob still sees it in his own listings");

    let page = |i: usize, cell: &SweetCell| {
        let (conductor, zome, org) = (&w.conductors[i], cell.zome("offers"), w.org.clone());
        async move {
            let r: Vec<Record> = conductor.call(&zome, "get_organization_offers", org).await;
            r
        }
    };
    assert!(lists(&page(0, &w.alice).await, &w.offer), "an administrator sees it on the organisation's page");
    assert!(!lists(&page(3, &w.mallory).await, &w.offer), "a member outside the organisation does not");

    let _: Record = w.conductors[1]
        .call(&w.bob.zome("offers"), "remove_offer", json!({ "original_action_hash": w.offer, "reason": null }))
        .await;
    w.sync().await;
    assert_eq!(status_of(&w, &w.offer).await.status, "Removed", "and Bob removes it while the organisation is closed");
}

/// While an organisation is suspended, its listings can be removed, and nothing else.
/// Its coordinator removes one listing and its poster another, and both removals count:
/// they still read removed after reinstatement. An edit by either, and a restore by the
/// coordinator, are refused.
///
/// **To make this go red:**
/// - in `revision_counts` (`utils/src/listing_authority.rs`), drop the `if removal`
///   arm for a grant (Carol's removal does not count) or for the creator's own
///   (Bob's does not);
/// - in the offers coordinator, ask `can_i` instead of `can_i_to_remove` in
///   `grant_to_moderate` (Carol's removal is refused);
/// - or drop `refuse_while_organisation_out` from `update_offer` (the edits are
///   refused, but not for this reason).
#[tokio::test(flavor = "multi_thread")]
async fn while_an_organisation_is_suspended_its_listings_can_only_be_removed() {
    let w = world().await;
    let mut input = sample_offer("Bob's second", w.service_type.clone(), w.fpf.clone());
    input.organization = Some(w.org.clone());
    let second: Record = w.conductors[1].call(&w.bob.zome("offers"), "create_offer", input).await;
    let second = second.action_address().clone();
    w.sync().await;
    suspend_the_organisation(&w).await;

    let edit = |root: &ActionHash| {
        json!({
            "original_action_hash": root,
            "previous_action_hash": root,
            "updated_offer": sample_offer("Edited while suspended", w.service_type.clone(), w.fpf.clone()).offer,
            "service_type_hash": w.service_type,
            "medium_of_exchange_hashes": [w.fpf],
        })
    };
    let by_carol = reason(
        w.conductors[2].call_fallible::<_, Record>(&w.carol.zome("offers"), "update_offer", edit(&w.offer)).await,
    );
    refused(&by_carol, PAUSED, "a coordinator's edit while the organisation is suspended");
    let by_bob = reason(
        w.conductors[1].call_fallible::<_, Record>(&w.bob.zome("offers"), "update_offer", edit(&second)).await,
    );
    refused(&by_bob, PAUSED, "the poster's edit while the organisation is suspended");

    let _: Record = w.conductors[2]
        .call(&w.carol.zome("offers"), "remove_offer", json!({ "original_action_hash": w.offer, "reason": "The reason for the suspension" }))
        .await;
    let _: Record = w.conductors[1]
        .call(&w.bob.zome("offers"), "remove_offer", json!({ "original_action_hash": second, "reason": null }))
        .await;
    w.sync().await;
    assert_eq!(status_of(&w, &w.offer).await.status, "Removed", "the coordinator's removal counts");
    assert_eq!(status_of(&w, &second).await.status, "Removed", "the poster's removal counts");

    let restore = reason(
        w.conductors[2]
            .call_fallible::<_, Record>(&w.carol.zome("offers"), "restore_offer", json!({ "original_action_hash": w.offer, "reason": "Back" }))
            .await,
    );
    refused(&restore, PAUSED, "a coordinator's restore while the organisation is suspended");

    reinstate_the_organisation(&w).await;
    assert_eq!(status_of(&w, &w.offer).await.status, "Removed", "still removed after reinstatement");
    assert_eq!(status_of(&w, &second).await.status, "Removed", "still removed after reinstatement");
}

/// While an organisation is suspended, administrators and stewards act as usual, its
/// posters and coordinators only remove, and nothing new is agreed on its listings
/// (Sam, 30 December). All through the app:
/// - Alice, an administrator, archives the offer and the request she posted for the
///   organisation, and removes and restores another offer of hers; each change counts,
///   and the archive still reads archived after reinstatement. She also edits Bob's;
/// - Bob, the poster, cannot archive his offer, nor edit or archive his request;
/// - Carol cannot propose on Bob's offer from the interest she holds, and Bob cannot
///   accept Mallory's open proposal;
/// - Carol cannot name her own offer for the organisation as the return in a proposal
///   on Alice's personal offer, a service for a service; and Alice can neither accept
///   nor counter the one Carol made before the suspension.
///
/// **To make this go red:** have `creator_grant_while_out` (`utils/src/listing_authority.rs`)
/// return no grant, or skip it in the requests coordinator's `grant_to_change` or the
/// offers coordinator's `grant_to_moderate` (one of Alice's changes does not count); drop `refuse_while_organisation_out`
/// from `archive_offer`, `update_request` or `archive_request`; or drop the
/// `revision_shown_publicly` check on the return's offer from `create_agreement`, or
/// `refuse_if_return_gone` from `respond_to_agreement` or `counter_agreement`.
#[tokio::test(flavor = "multi_thread")]
async fn administrators_act_as_usual_and_nothing_new_is_agreed_while_suspended() {
    let w = world().await;
    let mut alices_for_the_org = sample_offer("Alice's, for Bob's", w.service_type.clone(), w.fpf.clone());
    alices_for_the_org.organization = Some(w.org.clone());
    let alices_for_the_org: Record = w.conductors[0].call(&w.alice.zome("offers"), "create_offer", alices_for_the_org).await;
    let alices_for_the_org = alices_for_the_org.action_address().clone();
    let mut alices_to_restore = sample_offer("Alice's second, for Bob's", w.service_type.clone(), w.fpf.clone());
    alices_to_restore.organization = Some(w.org.clone());
    let alices_to_restore: Record = w.conductors[0].call(&w.alice.zome("offers"), "create_offer", alices_to_restore).await;
    let alices_to_restore = alices_to_restore.action_address().clone();
    let mut alices_request = sample_request("Alice's need, for Bob's", w.service_type.clone(), w.fpf.clone());
    alices_request.organization = Some(w.org.clone());
    let alices_request: Record = w.conductors[0].call(&w.alice.zome("requests"), "create_request", alices_request).await;
    let alices_request = alices_request.action_address().clone();
    let service_exchange = a_medium(&w.conductors[0], &w.alice, "EXCHANGE_SERVICES", "Service Exchange").await;
    w.sync().await;
    let alices_own: Record = w.conductors[0]
        .call(&w.alice.zome("offers"), "create_offer", sample_offer("Alice's own", w.service_type.clone(), service_exchange.clone()))
        .await;
    let alices_own = alices_own.action_address().clone();
    let alices_other: Record = w.conductors[0]
        .call(&w.alice.zome("offers"), "create_offer", sample_offer("Alice's other", w.service_type.clone(), service_exchange.clone()))
        .await;
    let alices_other = alices_other.action_address().clone();
    let mut carols_for_the_org = sample_offer("Carol's, for Bob's", w.service_type.clone(), w.fpf.clone());
    carols_for_the_org.organization = Some(w.org.clone());
    let carols_for_the_org: Record = w.conductors[2].call(&w.carol.zome("offers"), "create_offer", carols_for_the_org).await;
    let carols_for_the_org = carols_for_the_org.action_address().clone();
    let mut bobs_request = sample_request("Bob's need, for Bob's", w.service_type.clone(), w.fpf.clone());
    bobs_request.organization = Some(w.org.clone());
    let bobs_request: Record = w.conductors[1].call(&w.bob.zome("requests"), "create_request", bobs_request).await;
    let bobs_request = bobs_request.action_address().clone();
    w.sync().await;
    let mallorys = proposal_by(&w, 3, &w.mallory).await;
    let in_bobs: Record = w.conductors[2]
        .call(&w.carol.zome("exchanges"), "create_interest", json!({ "listing": w.offer, "listing_type": "Offer" }))
        .await;
    let in_alices: Record = w.conductors[2]
        .call(&w.carol.zome("exchanges"), "create_interest", json!({ "listing": alices_own, "listing_type": "Offer" }))
        .await;
    let in_alices_other: Record = w.conductors[2]
        .call(&w.carol.zome("exchanges"), "create_interest", json!({ "listing": alices_other, "listing_type": "Offer" }))
        .await;
    w.sync().await;
    // A service for a service: Alice gives, and Carol's offer for the organisation is the
    // return, by its title. Valid in every way, so only the organisation's status refuses.
    let with_a_return = |listing: &ActionHash, interest: &ActionHash| {
        json!({
            "listing": listing,
            "listing_type": "Offer",
            "interest": interest,
            "primary": { "direction": "Provide", "resource_conforms_to": "Web design", "resource_kind": "Service", "quantity": { "value": "2", "unit": "h" } },
            "reciprocal": { "direction": "Receive", "resource_conforms_to": "Carol's, for Bob's", "resource_kind": "Service", "quantity": null },
            "medium": "Service Exchange",
            "medium_hash": service_exchange,
            "reciprocal_offer": carols_for_the_org,
            "terms": "",
            "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
        })
    };
    let before: Record = w.conductors[2]
        .call(&w.carol.zome("exchanges"), "create_agreement", with_a_return(&alices_other, in_alices_other.action_address()))
        .await;
    w.sync().await;
    suspend_the_organisation(&w).await;

    // Administrators act as usual.
    let archived: bool = w.conductors[0].call(&w.alice.zome("offers"), "archive_offer", alices_for_the_org.clone()).await;
    assert!(archived, "Alice archives the offer she posted");
    let _: Record = w.conductors[0]
        .call(
            &w.alice.zome("offers"),
            "update_offer",
            json!({
                "original_action_hash": w.offer,
                "previous_action_hash": w.offer,
                "updated_offer": sample_offer("Edited by an administrator", w.service_type.clone(), w.fpf.clone()).offer,
                "service_type_hash": w.service_type,
                "medium_of_exchange_hashes": [w.fpf],
            }),
        )
        .await;
    let _: bool = w.conductors[0].call(&w.alice.zome("requests"), "archive_request", alices_request.clone()).await;
    let _: Record = w.conductors[0]
        .call(&w.alice.zome("offers"), "remove_offer", json!({ "original_action_hash": alices_to_restore, "reason": null }))
        .await;
    w.sync().await;
    let _: Record = w.conductors[0]
        .call(&w.alice.zome("offers"), "restore_offer", json!({ "original_action_hash": alices_to_restore, "reason": null }))
        .await;
    w.sync().await;
    assert_eq!(status_of(&w, &alices_for_the_org).await.status, "Archived", "her archive counts while the organisation is suspended");
    assert_eq!(request_status_of(&w, &alices_request).await, "Archived", "and so does her archive of the request she posted");
    assert_eq!(status_of(&w, &alices_to_restore).await.status, "Active", "and her restore of her own removal");

    // Its poster only removes, offers and requests alike.
    let bobs_archive = reason(
        w.conductors[1].call_fallible::<_, bool>(&w.bob.zome("offers"), "archive_offer", w.offer.clone()).await,
    );
    refused(&bobs_archive, PAUSED, "the poster's archive while the organisation is suspended");
    let bobs_edit = reason(
        w.conductors[1]
            .call_fallible::<_, Record>(
                &w.bob.zome("requests"),
                "update_request",
                json!({
                    "original_action_hash": bobs_request,
                    "previous_action_hash": bobs_request,
                    "updated_request": sample_request("Edited while suspended", w.service_type.clone(), w.fpf.clone()).request,
                    "service_type_hash": w.service_type,
                    "medium_of_exchange_hashes": [w.fpf],
                }),
            )
            .await,
    );
    refused(&bobs_edit, PAUSED, "the poster's edit of a request while the organisation is suspended");
    let bobs_request_archive = reason(
        w.conductors[1].call_fallible::<_, bool>(&w.bob.zome("requests"), "archive_request", bobs_request.clone()).await,
    );
    refused(&bobs_request_archive, PAUSED, "the poster's archive of a request while the organisation is suspended");

    // Nothing new is agreed on its listings.
    let carols_proposal = reason(
        w.conductors[2]
            .call_fallible::<_, Record>(&w.carol.zome("exchanges"), "create_agreement", proposal_input(&w, in_bobs.action_address()))
            .await,
    );
    refused(&carols_proposal, PAUSED, "a proposal on a suspended organisation's listing");
    let bobs_yes = reason(
        w.conductors[1]
            .call_fallible::<_, Record>(
                &w.bob.zome("exchanges"),
                "respond_to_agreement",
                json!({ "agreement": mallorys.action_address(), "accepted": true, "note": "Yes" }),
            )
            .await,
    );
    refused(&bobs_yes, PAUSED, "accepting a proposal on a suspended organisation's listing");
    let carols_return = reason(
        w.conductors[2]
            .call_fallible::<_, Record>(&w.carol.zome("exchanges"), "create_agreement", with_a_return(&alices_own, in_alices.action_address()))
            .await,
    );
    refused(&carols_return, PAUSED, "a suspended organisation's offer named as the return");
    let alices_yes = reason(
        w.conductors[0]
            .call_fallible::<_, Record>(
                &w.alice.zome("exchanges"),
                "respond_to_agreement",
                json!({ "agreement": before.action_address(), "accepted": true, "note": "Yes" }),
            )
            .await,
    );
    refused(&alices_yes, PAUSED, "accepting a proposal whose return is a suspended organisation's offer");
    let alices_counter = reason(
        w.conductors[0]
            .call_fallible::<_, Record>(
                &w.alice.zome("exchanges"),
                "counter_agreement",
                json!({
                    "agreement": before.action_address(),
                    "primary_quantity": { "value": "3", "unit": "h" },
                    "reciprocal_quantity": null,
                    "delivery_timeframe": { "Preset": "WithinTwoWeeks" }
                }),
            )
            .await,
    );
    refused(&alices_counter, PAUSED, "countering with a suspended organisation's offer as the return");

    reinstate_the_organisation(&w).await;
    assert_eq!(status_of(&w, &alices_for_the_org).await.status, "Archived", "and it stays archived after reinstatement");
}

/// A poster's own change carries no grant, or their moderation grant; any other grant
/// is refused. A grant on the read side is asked only whether it stood, not what it
/// covers, so a poster of a suspended organisation carrying, say, their member grant
/// would otherwise make an edit count. Mallory, a coordinator, posts an offer for the
/// organisation through the app; once it is suspended she writes an edit of it, with a
/// modified client, carrying her member grant. Validation refuses it.
///
/// **To make this go red:** drop the creator's grant check (`CreatorGrantNotModeration`)
/// from `check_listing_authority` in `utils/src/listing_authority.rs`: the edit is
/// written.
#[tokio::test(flavor = "multi_thread")]
async fn a_poster_changes_their_listing_with_no_grant_or_their_moderation_grant() {
    let w = world().await;
    let mallory_user = user_of(&w.conductors[3], &w.mallory).await;
    invite_and_accept(
        (&w.conductors[1], &w.bob),
        "users_organizations",
        "invite_coordinator_to_organization",
        json!({ "organization_original_action_hash": w.org, "user_original_action_hash": mallory_user }),
        (&w.conductors[3], &w.mallory),
        &[&w.alice, &w.bob, &w.carol, &w.mallory],
    )
    .await;
    w.sync().await;
    let mut input = sample_offer("Mallory's, for Bob's", w.service_type.clone(), w.fpf.clone());
    input.organization = Some(w.org.clone());
    let hers: Record = w.conductors[3].call(&w.mallory.zome("offers"), "create_offer", input).await;
    w.sync().await;
    let member = grant_for(&w.conductors[3], &w.mallory, "member", None).await;
    suspend_the_organisation(&w).await;

    let mut edited = offer_of(&hers);
    edited.description = "Edited on her member grant".to_string();
    edited.grant = Some(member);
    let forged = forge_update(&w.conductors[3], &w.mallory, hers.action_address(), edited).await;
    refused(&forged, "with no grant, or with their moderation grant", "a poster's edit carrying their member grant");
}

/// No listing is posted for an organisation while it is suspended. Through the app it
/// is refused. Mallory, a coordinator there with a modified client, writes one anyway
/// with her coordinator grant (validation cannot see the organisation's status) and
/// links it into the active list: it is never listed, not even after reinstatement.
///
/// **To make this go red:** drop `refuse_while_organisation_out` from `create_offer`
/// (Bob's offer is written), or drop the posted-when-accepted half of `shown_publicly`
/// (Mallory's offer is listed after reinstatement).
#[tokio::test(flavor = "multi_thread")]
async fn no_listing_is_posted_for_a_suspended_organisation() {
    const ACTIVE_OFFERS: u8 = 2; // LinkTypes::ActiveOffers in offers_integrity
    let w = world().await;
    let mallory_user = user_of(&w.conductors[3], &w.mallory).await;
    invite_and_accept(
        (&w.conductors[1], &w.bob),
        "users_organizations",
        "invite_coordinator_to_organization",
        json!({ "organization_original_action_hash": w.org, "user_original_action_hash": mallory_user }),
        (&w.conductors[3], &w.mallory),
        &[&w.alice, &w.bob, &w.carol, &w.mallory],
    )
    .await;
    w.sync().await;
    let template = offer_of(&w.latest(3, &w.mallory).await);
    let member = grant_for(&w.conductors[3], &w.mallory, "member", None).await;
    let coordinator = grant_for(&w.conductors[3], &w.mallory, "org_coordinator", Some(&w.org)).await;
    suspend_the_organisation(&w).await;

    let mut input = sample_offer("Posted while suspended", w.service_type.clone(), w.fpf.clone());
    input.organization = Some(w.org.clone());
    let through_the_app = reason(
        w.conductors[1].call_fallible::<_, Record>(&w.bob.zome("offers"), "create_offer", input).await,
    );
    refused(&through_the_app, PAUSED, "posting for a suspended organisation");

    let mut forged = template.clone();
    forged.title = "Posted past the app while suspended".into();
    forged.grant = Some(member);
    forged.organization_grant = Some(coordinator);
    let posted = forge_entry(&w.conductors[3], &w.mallory, "offers_integrity", 0, forged)
        .await
        .expect("validation cannot see the organisation's status, so the offer is written");
    // Into the bucket of the week it was written in, as the active list's rule asks (#626).
    let written: Option<Record> = w.conductors[3].call(&w.mallory.zome("forge"), "forge_get", posted.clone()).await;
    let week = written.expect("her offer is on her chain").action().timestamp().as_micros().div_euclid(604_800_000_000);
    let base: EntryHash = w.conductors[3]
        .call(&w.mallory.zome("forge"), "forge_path_hash", format!("offers.active.w{week}"))
        .await;
    let index = zome_index(&w.conductors[3], &w.mallory, "offers_integrity").await;
    let _: ActionHash = w.conductors[3]
        .call(
            &w.mallory.zome("forge"),
            "forge_link",
            json!({
                "base": AnyLinkableHash::from(base),
                "target": AnyLinkableHash::from(posted.clone()),
                "zome_index": index,
                "link_type": ACTIVE_OFFERS,
                "tag": Vec::<u8>::new(),
            }),
        )
        .await;

    reinstate_the_organisation(&w).await;
    let listed = active_offers(&w).await;
    assert!(lists(&listed, &w.offer), "the organisation's earlier offer is back");
    assert!(!lists(&listed, &posted), "the offer posted while it was suspended never is");
}
