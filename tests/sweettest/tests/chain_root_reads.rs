//! Reads and deletes given a revision hash, as the interface holds one once a record has
//! been edited (#229).
//!
//! Every update link is anchored at the chain root (#184), so a `get_latest_*_record`
//! asked with a revision found no links and returned that revision as if it were the
//! latest. Each read case edits a record twice and asks with the first revision: against
//! the unpatched zomes it returns the first edit.
//!
//! A delete left an edited listing reachable. It never removed the active list's link,
//! which an edit moves to the newest revision, nor the service type and medium links each
//! edit makes from its revision, and it deleted only the one record it was given. Each
//! delete case is one the unpatched zomes leave listed: two edits deleted through the
//! first revision, or one edit deleted through the root. Three more: an archived listing
//! deleted leaves the archived list; a listing whose edit named a medium again leaves the
//! medium's list, with no link left from the revision; and a service type's list holding
//! a link whose listing no longer reads skips it, where it failed the whole list.

use holochain::prelude::*;
use holochain::sweettest::*;
use requests_and_offers_sweettest::common::*;

/// Alice, the progenitor, with an accepted profile and one service type to name.
async fn alice_ready() -> (SweetConductorBatch, SweetCell, SweetCell, ActionHash, ActionHash) {
    let (conductors, alice, bob) = setup_two_agents_with_alice_as_progenitor().await;

    conductors[0]
        .call::<_, Record>(&alice.zome("users_organizations"), "create_user", sample_user("Alice"))
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let alice_links: Vec<Link> = conductors[0]
        .call(&alice.zome("users_organizations"), "get_agent_user", alice.agent_pubkey().clone())
        .await;
    let alice_user_hash = alice_links[0].target.clone().into_action_hash().unwrap();
    accept_entity(&conductors[0], &alice, ENTITY_USERS, alice_user_hash.clone()).await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let st_record: Record = conductors[0]
        .call(
            &alice.zome("service_types"),
            "create_service_type",
            sample_service_type("Chain root reads"),
        )
        .await;
    let st_hash = st_record.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    (conductors, alice, bob, alice_user_hash, st_hash)
}

fn hash_of(record: &Record) -> ActionHash {
    record.signed_action.hashed.hash.clone()
}

// ── Offers ───────────────────────────────────────────────────

async fn edit_offer(
    conductor: &SweetConductor,
    cell: &SweetCell,
    original: &ActionHash,
    previous: &ActionHash,
    title: &str,
    st_hash: &ActionHash,
) -> Record {
    conductor
        .call(
            &cell.zome("offers"),
            "update_offer",
            serde_json::json!({
                "original_action_hash": original,
                "previous_action_hash": previous,
                "updated_offer": sample_offer(title, st_hash.clone()).offer,
                "service_type_hash": st_hash,
                "medium_of_exchange_hashes": []
            }),
        )
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn an_offer_read_through_its_first_revision_is_its_latest() {
    let (conductors, alice, bob, _, st_hash) = alice_ready().await;

    let created: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Created", st_hash.clone()))
        .await;
    let root = hash_of(&created);
    let first = hash_of(&edit_offer(&conductors[0], &alice, &root, &root, "First edit", &st_hash).await);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    // The interface's "original" after one edit is the revision it read back.
    edit_offer(&conductors[0], &alice, &first, &first, "Second edit", &st_hash).await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let latest: Option<Record> = conductors[1]
        .call(&bob.zome("offers"), "get_latest_offer_record", first)
        .await;
    let latest: Offer = latest.expect("found").entry().to_app_option().unwrap().expect("entry");
    assert_eq!(latest.title, "Second edit", "read from a revision, the latest is the second edit");
}

/// Every surface that lists an offer, read once it has been deleted.
async fn assert_offer_gone(
    conductors: &SweetConductorBatch,
    alice: &SweetCell,
    bob: &SweetCell,
    alice_user_hash: &ActionHash,
    st_hash: &ActionHash,
    hashes: &[ActionHash],
) {
    let active: Vec<Record> = conductors[1]
        .call(&bob.zome("offers"), "get_active_offers", ())
        .await;
    assert!(active.is_empty(), "not in the active list");
    let for_type: Vec<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_offers_for_service_type", st_hash.clone())
        .await;
    assert!(for_type.is_empty(), "not under its service type");
    // Both read the author's own links, so they are asked as the author.
    let users: Vec<Record> = conductors[0]
        .call(&alice.zome("offers"), "get_user_offers", alice_user_hash.clone())
        .await;
    assert!(users.is_empty(), "not in the member's offers");
    let mine: Vec<Record> = conductors[0]
        .call(&alice.zome("offers"), "get_my_listings", alice_user_hash.clone())
        .await;
    assert!(mine.is_empty(), "not in the member's own listings");
    for hash in hashes {
        let latest: Option<Record> = conductors[1]
            .call(&bob.zome("offers"), "get_latest_offer_record", hash.clone())
            .await;
        assert!(latest.is_none(), "not read from its root or any revision");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_offer_deleted_through_its_first_revision_after_two_edits_leaves_every_list() {
    let (conductors, alice, bob, alice_user_hash, st_hash) = alice_ready().await;

    let created: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Created", st_hash.clone()))
        .await;
    let root = hash_of(&created);
    let first = hash_of(&edit_offer(&conductors[0], &alice, &root, &root, "First edit", &st_hash).await);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let second =
        hash_of(&edit_offer(&conductors[0], &alice, &first, &first, "Second edit", &st_hash).await);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let _: bool = conductors[0]
        .call(&alice.zome("offers"), "delete_offer", first.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    assert_offer_gone(&conductors, &alice, &bob, &alice_user_hash, &st_hash, &[root, first, second])
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_offer_deleted_through_its_root_after_an_edit_leaves_every_list() {
    let (conductors, alice, bob, alice_user_hash, st_hash) = alice_ready().await;

    let created: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Created", st_hash.clone()))
        .await;
    let root = hash_of(&created);
    let revision = hash_of(&edit_offer(&conductors[0], &alice, &root, &root, "Edited", &st_hash).await);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let _: bool = conductors[0]
        .call(&alice.zome("offers"), "delete_offer", root.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    assert_offer_gone(&conductors, &alice, &bob, &alice_user_hash, &st_hash, &[root, revision]).await;
}

// ── Requests ─────────────────────────────────────────────────

async fn edit_request(
    conductor: &SweetConductor,
    cell: &SweetCell,
    original: &ActionHash,
    previous: &ActionHash,
    title: &str,
    st_hash: &ActionHash,
) -> Record {
    conductor
        .call(
            &cell.zome("requests"),
            "update_request",
            serde_json::json!({
                "original_action_hash": original,
                "previous_action_hash": previous,
                "updated_request": sample_request(title, st_hash.clone()).request,
                "service_type_hash": st_hash,
                "medium_of_exchange_hashes": []
            }),
        )
        .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_read_through_its_first_revision_is_its_latest() {
    let (conductors, alice, bob, _, st_hash) = alice_ready().await;

    let created: Record = conductors[0]
        .call(&alice.zome("requests"), "create_request", sample_request("Created", st_hash.clone()))
        .await;
    let root = hash_of(&created);
    let first =
        hash_of(&edit_request(&conductors[0], &alice, &root, &root, "First edit", &st_hash).await);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    edit_request(&conductors[0], &alice, &first, &first, "Second edit", &st_hash).await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let latest: Option<Record> = conductors[1]
        .call(&bob.zome("requests"), "get_latest_request_record", first)
        .await;
    let latest: Request = latest.expect("found").entry().to_app_option().unwrap().expect("entry");
    assert_eq!(latest.title, "Second edit", "read from a revision, the latest is the second edit");
}

/// Every surface that lists a request, read once it has been deleted.
async fn assert_request_gone(
    conductors: &SweetConductorBatch,
    alice: &SweetCell,
    bob: &SweetCell,
    alice_user_hash: &ActionHash,
    st_hash: &ActionHash,
    hashes: &[ActionHash],
) {
    let active: Vec<Record> = conductors[1]
        .call(&bob.zome("requests"), "get_active_requests", ())
        .await;
    assert!(active.is_empty(), "not in the active list");
    let for_type: Vec<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_requests_for_service_type", st_hash.clone())
        .await;
    assert!(for_type.is_empty(), "not under its service type");
    // Both read the author's own links, so they are asked as the author.
    let users: Vec<Record> = conductors[0]
        .call(&alice.zome("requests"), "get_user_requests", alice_user_hash.clone())
        .await;
    assert!(users.is_empty(), "not in the member's requests");
    let mine: Vec<Record> = conductors[0]
        .call(&alice.zome("requests"), "get_my_listings", alice_user_hash.clone())
        .await;
    assert!(mine.is_empty(), "not in the member's own listings");
    for hash in hashes {
        let latest: Option<Record> = conductors[1]
            .call(&bob.zome("requests"), "get_latest_request_record", hash.clone())
            .await;
        assert!(latest.is_none(), "not read from its root or any revision");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_deleted_through_its_first_revision_after_two_edits_leaves_every_list() {
    let (conductors, alice, bob, alice_user_hash, st_hash) = alice_ready().await;

    let created: Record = conductors[0]
        .call(&alice.zome("requests"), "create_request", sample_request("Created", st_hash.clone()))
        .await;
    let root = hash_of(&created);
    let first =
        hash_of(&edit_request(&conductors[0], &alice, &root, &root, "First edit", &st_hash).await);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let second =
        hash_of(&edit_request(&conductors[0], &alice, &first, &first, "Second edit", &st_hash).await);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let _: bool = conductors[0]
        .call(&alice.zome("requests"), "delete_request", first.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    assert_request_gone(&conductors, &alice, &bob, &alice_user_hash, &st_hash, &[root, first, second])
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_deleted_through_its_root_after_an_edit_leaves_every_list() {
    let (conductors, alice, bob, alice_user_hash, st_hash) = alice_ready().await;

    let created: Record = conductors[0]
        .call(&alice.zome("requests"), "create_request", sample_request("Created", st_hash.clone()))
        .await;
    let root = hash_of(&created);
    let revision =
        hash_of(&edit_request(&conductors[0], &alice, &root, &root, "Edited", &st_hash).await);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let _: bool = conductors[0]
        .call(&alice.zome("requests"), "delete_request", root.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    assert_request_gone(&conductors, &alice, &bob, &alice_user_hash, &st_hash, &[root, revision])
        .await;
}

// ── Users, organisations, statuses ───────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn a_user_read_through_their_first_revision_is_their_latest() {
    let (conductors, alice, bob) = setup_two_agents_with_alice_as_progenitor().await;

    let created: Record = conductors[0]
        .call(&alice.zome("users_organizations"), "create_user", sample_user("Alice"))
        .await;
    let root = hash_of(&created);
    let edit = |original: ActionHash, previous: ActionHash, bio: &str| UpdateUserInput {
        original_action_hash: original,
        previous_action_hash: previous,
        updated_user: UserInput { bio: bio.to_string(), ..sample_user("Alice") },
    };
    let first: Record = conductors[0]
        .call(&alice.zome("users_organizations"), "update_user", edit(root.clone(), root, "First edit"))
        .await;
    let first = hash_of(&first);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let _: Record = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "update_user",
            edit(first.clone(), first.clone(), "Second edit"),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let latest: Option<Record> = conductors[1]
        .call(&bob.zome("users_organizations"), "get_latest_user_record", first)
        .await;
    let latest: User = latest.expect("found").entry().to_app_option().unwrap().expect("entry");
    assert_eq!(latest.bio, "Second edit", "read from a revision, the latest is the second edit");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_organisation_read_through_its_first_revision_is_its_latest() {
    let (conductors, alice, bob, _, _) = alice_ready().await;

    let created: Record = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "create_organization",
            sample_organization("Created"),
        )
        .await;
    let root = hash_of(&created);
    let edit = |original: &ActionHash, previous: &ActionHash, name: &str| {
        serde_json::json!({
            "original_action_hash": original,
            "previous_action_hash": previous,
            "updated_organization": sample_organization(name)
        })
    };
    let first: Record = conductors[0]
        .call(&alice.zome("users_organizations"), "update_organization", edit(&root, &root, "First edit"))
        .await;
    let first = hash_of(&first);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let _: Record = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "update_organization",
            edit(&first, &first, "Second edit"),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let latest: Option<Record> = conductors[1]
        .call(&bob.zome("users_organizations"), "get_latest_organization_record", first)
        .await;
    let latest: Organization =
        latest.expect("found").entry().to_app_option().unwrap().expect("entry");
    assert_eq!(latest.name, "Second edit", "read from a revision, the latest is the second edit");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_status_read_through_its_first_revision_is_its_latest() {
    // Alice's own profile is what registers her, the progenitor, as an administrator.
    let (conductors, alice, bob, _, _) = alice_ready().await;

    conductors[1]
        .call::<_, Record>(&bob.zome("users_organizations"), "create_user", sample_user("Bob"))
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let bob_links: Vec<Link> = conductors[1]
        .call(&bob.zome("users_organizations"), "get_agent_user", bob.agent_pubkey().clone())
        .await;
    let bob_user_hash = bob_links[0].target.clone().into_action_hash().unwrap();

    // Accepting is the status's first revision.
    accept_entity(&conductors[0], &alice, ENTITY_USERS, bob_user_hash.clone()).await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let first: Option<Record> = conductors[0]
        .call(
            &alice.zome("administration"),
            "get_latest_status_record_for_entity",
            serde_json::json!({ "entity": ENTITY_USERS, "entity_original_action_hash": bob_user_hash }),
        )
        .await;
    let first = hash_of(&first.expect("a status"));

    let _: Record = conductors[0]
        .call(
            &alice.zome("administration"),
            "update_entity_status",
            UpdateEntityStatusInput {
                entity: ENTITY_USERS.to_string(),
                entity_original_action_hash: bob_user_hash,
                status_original_action_hash: first.clone(),
                status_previous_action_hash: first.clone(),
                new_status: rejected_status("a second revision"),
            },
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let latest: Option<Record> = conductors[1]
        .call(&bob.zome("administration"), "get_latest_status_record", first)
        .await;
    let latest: Status = latest.expect("found").entry().to_app_option().unwrap().expect("entry");
    assert_eq!(latest.status_type, "rejected", "read from a revision, the latest is the second");
}

// ── Service types and mediums of exchange ────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn a_service_type_read_through_its_first_revision_is_its_latest() {
    let (conductors, alice, bob, _, root) = alice_ready().await;

    let edit = |original: ActionHash, previous: ActionHash, name: &str| UpdateServiceTypeInput {
        original_action_hash: original,
        previous_action_hash: previous,
        updated_service_type: sample_service_type(name).service_type,
    };
    // update_service_type answers with the new revision's hash, not its record.
    let first: ActionHash = conductors[0]
        .call(&alice.zome("service_types"), "update_service_type", edit(root.clone(), root, "First edit"))
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let _: ActionHash = conductors[0]
        .call(
            &alice.zome("service_types"),
            "update_service_type",
            edit(first.clone(), first.clone(), "Second edit"),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let latest: Option<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_latest_service_type_record", first)
        .await;
    let latest: ServiceType = latest.expect("found").entry().to_app_option().unwrap().expect("entry");
    assert_eq!(latest.name, "Second edit", "read from a revision, the latest is the second edit");
}

#[derive(serde::Serialize, Debug)]
struct MoEUpdateInput {
    original_action_hash: ActionHash,
    previous_action_hash: ActionHash,
    updated_medium_of_exchange: MediumOfExchangeData,
}

#[tokio::test(flavor = "multi_thread")]
async fn a_medium_of_exchange_read_through_its_first_revision_is_its_latest() {
    let (conductors, alice, bob, _, _) = alice_ready().await;

    let suggested: Record = conductors[0]
        .call(
            &alice.zome("mediums_of_exchange"),
            "suggest_medium_of_exchange",
            sample_medium_of_exchange("ROOT", "Created"),
        )
        .await;
    let root = hash_of(&suggested);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let _: () = conductors[0]
        .call(&alice.zome("mediums_of_exchange"), "approve_medium_of_exchange", root.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let edit = |original: ActionHash, previous: ActionHash, name: &str| MoEUpdateInput {
        original_action_hash: original,
        previous_action_hash: previous,
        updated_medium_of_exchange: sample_medium_of_exchange("ROOT", name).medium_of_exchange,
    };
    // Approval may itself write a revision, so the first edit follows the latest.
    let approved: Option<Record> = conductors[0]
        .call(&alice.zome("mediums_of_exchange"), "get_latest_medium_of_exchange_record", root.clone())
        .await;
    let approved = hash_of(&approved.expect("the approved medium"));
    let first: Record = conductors[0]
        .call(
            &alice.zome("mediums_of_exchange"),
            "update_medium_of_exchange",
            edit(root.clone(), approved, "First edit"),
        )
        .await;
    let first = hash_of(&first);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let _: Record = conductors[0]
        .call(
            &alice.zome("mediums_of_exchange"),
            "update_medium_of_exchange",
            edit(first.clone(), first.clone(), "Second edit"),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let latest: Option<Record> = conductors[1]
        .call(&bob.zome("mediums_of_exchange"), "get_latest_medium_of_exchange_record", first)
        .await;
    let latest: MediumOfExchange =
        latest.expect("found").entry().to_app_option().unwrap().expect("entry");
    assert_eq!(latest.name, "Second edit", "read from a revision, the latest is the second edit");
}

// ── What a listing delete removes, case by case ──────────────

/// An approved medium of exchange, to name on a listing.
async fn an_approved_medium(
    conductors: &SweetConductorBatch,
    alice: &SweetCell,
    bob: &SweetCell,
    code: &str,
) -> ActionHash {
    let suggested: Record = conductors[0]
        .call(
            &alice.zome("mediums_of_exchange"),
            "suggest_medium_of_exchange",
            sample_medium_of_exchange(code, code),
        )
        .await;
    let medium = hash_of(&suggested);
    await_consistency_s(15, [alice, bob]).await.unwrap();
    let _: () = conductors[0]
        .call(&alice.zome("mediums_of_exchange"), "approve_medium_of_exchange", medium.clone())
        .await;
    await_consistency_s(15, [alice, bob]).await.unwrap();
    medium
}

#[tokio::test(flavor = "multi_thread")]
async fn an_archived_offer_deleted_leaves_the_archived_list() {
    let (conductors, alice, bob, _, st_hash) = alice_ready().await;

    let created: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Created", st_hash.clone()))
        .await;
    let root = hash_of(&created);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let _: bool = conductors[0]
        .call(&alice.zome("offers"), "archive_offer", root.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let archived: Vec<Record> = conductors[1]
        .call(&bob.zome("offers"), "get_archived_offers", ())
        .await;
    assert_eq!(archived.len(), 1, "archived before the delete");

    let _: bool = conductors[0]
        .call(&alice.zome("offers"), "delete_offer", root)
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let archived: Vec<Record> = conductors[1]
        .call(&bob.zome("offers"), "get_archived_offers", ())
        .await;
    assert!(archived.is_empty(), "not in the archived list");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_offer_edited_with_a_medium_and_deleted_leaves_the_medium_list() {
    let (conductors, alice, bob, _, st_hash) = alice_ready().await;
    let medium = an_approved_medium(&conductors, &alice, &bob, "HOURS").await;

    let mut input = sample_offer("Created", st_hash.clone());
    input.medium_of_exchange_hashes = vec![medium.clone()];
    let created: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", input)
        .await;
    let root = hash_of(&created);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    // The edit names the medium again, so its link is made from the revision.
    let edited: Record = conductors[0]
        .call(
            &alice.zome("offers"),
            "update_offer",
            serde_json::json!({
                "original_action_hash": root,
                "previous_action_hash": root,
                "updated_offer": sample_offer("Edited", st_hash.clone()).offer,
                "service_type_hash": st_hash,
                "medium_of_exchange_hashes": [medium]
            }),
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let _: bool = conductors[0]
        .call(&alice.zome("offers"), "delete_offer", root)
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let for_medium: Vec<Record> = conductors[1]
        .call(&bob.zome("mediums_of_exchange"), "get_offers_for_medium_of_exchange", medium)
        .await;
    assert!(for_medium.is_empty(), "not under its medium of exchange");
    // The list skips a listing that reads nothing, so it cannot tell a removed link from
    // one left pointing at a deleted revision. The revision's own links can.
    let from_revision: Vec<ActionHash> = conductors[1]
        .call(
            &bob.zome("mediums_of_exchange"),
            "get_mediums_of_exchange_for_entity",
            serde_json::json!({ "original_action_hash": hash_of(&edited), "entity": "offer" }),
        )
        .await;
    assert!(from_revision.is_empty(), "no medium link left from the revision");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_type_list_skips_a_link_whose_listing_reads_nothing() {
    let (conductors, alice, bob, _, st_hash) = alice_ready().await;

    let kept: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Kept", st_hash.clone()))
        .await;
    let gone: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Gone", st_hash.clone()))
        .await;
    let gone = hash_of(&gone);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let _: bool = conductors[0]
        .call(&alice.zome("offers"), "delete_offer", gone.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    // A link that outlived its listing, as one does while the link's authority and the
    // record's have not caught up with each other.
    let _: () = conductors[0]
        .call(
            &alice.zome("service_types"),
            "link_to_service_type",
            ServiceTypeLinkInput {
                service_type_hash: st_hash.clone(),
                action_hash: gone,
                entity: "offer".to_string(),
            },
        )
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let for_type: Vec<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_offers_for_service_type", st_hash)
        .await;
    assert_eq!(
        for_type.iter().map(hash_of).collect::<Vec<_>>(),
        vec![hash_of(&kept)],
        "the list holds the listing that reads, and skips the one that does not"
    );
}

// ── What a service type lists (#633) ─────────────────────────

fn titles_of_requests(records: &[Record]) -> Vec<String> {
    records
        .iter()
        .map(|record| record.entry().to_app_option::<Request>().unwrap().expect("entry").title)
        .collect()
}

fn titles_of_offers(records: &[Record]) -> Vec<String> {
    records
        .iter()
        .map(|record| record.entry().to_app_option::<Offer>().unwrap().expect("entry").title)
        .collect()
}

/// Each edit links the service type to its new revision and leaves the older links in
/// place, so the list returned the linked revisions: the root, then each edit, three
/// entries for one listing, the first of them stale.
#[tokio::test(flavor = "multi_thread")]
async fn a_listing_edited_after_linking_is_listed_once_as_its_latest_revision() {
    let (conductors, alice, bob, _, st_hash) = alice_ready().await;

    let request: Record = conductors[0]
        .call(&alice.zome("requests"), "create_request", sample_request("Created", st_hash.clone()))
        .await;
    let offer: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Created", st_hash.clone()))
        .await;
    let (request_root, offer_root) = (hash_of(&request), hash_of(&offer));
    let first_request =
        hash_of(&edit_request(&conductors[0], &alice, &request_root, &request_root, "First edit", &st_hash).await);
    let first_offer =
        hash_of(&edit_offer(&conductors[0], &alice, &offer_root, &offer_root, "First edit", &st_hash).await);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    // The interface's "original" after one edit is the revision it read back.
    let second_request =
        edit_request(&conductors[0], &alice, &first_request, &first_request, "Second edit", &st_hash).await;
    let second_offer =
        edit_offer(&conductors[0], &alice, &first_offer, &first_offer, "Second edit", &st_hash).await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let requests: Vec<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_requests_for_service_type", st_hash.clone())
        .await;
    assert_eq!(requests.iter().map(hash_of).collect::<Vec<_>>(), vec![hash_of(&second_request)]);
    assert_eq!(titles_of_requests(&requests), vec!["Second edit"], "the request, once, as its latest revision");

    let offers: Vec<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_offers_for_service_type", st_hash)
        .await;
    assert_eq!(offers.iter().map(hash_of).collect::<Vec<_>>(), vec![hash_of(&second_offer)]);
    assert_eq!(titles_of_offers(&offers), vec!["Second edit"], "the offer, once, as its latest revision");
}

/// Archiving keeps a listing's service type links, so the list returned it.
#[tokio::test(flavor = "multi_thread")]
async fn an_archived_listing_is_not_listed_under_its_service_type() {
    let (conductors, alice, bob, _, st_hash) = alice_ready().await;

    let kept_request: Record = conductors[0]
        .call(&alice.zome("requests"), "create_request", sample_request("Kept", st_hash.clone()))
        .await;
    let archived_request: Record = conductors[0]
        .call(&alice.zome("requests"), "create_request", sample_request("Archived", st_hash.clone()))
        .await;
    let kept_offer: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Kept", st_hash.clone()))
        .await;
    let archived_offer: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Archived", st_hash.clone()))
        .await;
    // Edited first, so a revision's link names the service type as well as the root's.
    let request_root = hash_of(&archived_request);
    let offer_root = hash_of(&archived_offer);
    let request_revision =
        hash_of(&edit_request(&conductors[0], &alice, &request_root, &request_root, "Archived", &st_hash).await);
    let offer_revision =
        hash_of(&edit_offer(&conductors[0], &alice, &offer_root, &offer_root, "Archived", &st_hash).await);
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let _: bool = conductors[0]
        .call(&alice.zome("requests"), "archive_request", request_revision)
        .await;
    let _: bool = conductors[0]
        .call(&alice.zome("offers"), "archive_offer", offer_revision)
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let requests: Vec<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_requests_for_service_type", st_hash.clone())
        .await;
    assert_eq!(
        requests.iter().map(hash_of).collect::<Vec<_>>(),
        vec![hash_of(&kept_request)],
        "the active request only"
    );
    let offers: Vec<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_offers_for_service_type", st_hash)
        .await;
    assert_eq!(
        offers.iter().map(hash_of).collect::<Vec<_>>(),
        vec![hash_of(&kept_offer)],
        "the active offer only"
    );
}

/// An edit that names another service type links the new one from the revision and
/// leaves the root's link to the old one, so the old type kept listing it.
#[tokio::test(flavor = "multi_thread")]
async fn a_listing_whose_edit_changed_its_service_type_leaves_the_old_one() {
    let (conductors, alice, bob, _, old_type) = alice_ready().await;
    let new_type: Record = conductors[0]
        .call(&alice.zome("service_types"), "create_service_type", sample_service_type("The new type"))
        .await;
    let new_type = hash_of(&new_type);

    let request: Record = conductors[0]
        .call(&alice.zome("requests"), "create_request", sample_request("Created", old_type.clone()))
        .await;
    let offer: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Created", old_type.clone()))
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let edited_request =
        edit_request(&conductors[0], &alice, &hash_of(&request), &hash_of(&request), "Moved", &new_type).await;
    let edited_offer =
        edit_offer(&conductors[0], &alice, &hash_of(&offer), &hash_of(&offer), "Moved", &new_type).await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let under_old: Vec<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_requests_for_service_type", old_type.clone())
        .await;
    assert!(under_old.is_empty(), "the request left its old type");
    let under_new: Vec<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_requests_for_service_type", new_type.clone())
        .await;
    assert_eq!(under_new.iter().map(hash_of).collect::<Vec<_>>(), vec![hash_of(&edited_request)]);

    let under_old: Vec<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_offers_for_service_type", old_type)
        .await;
    assert!(under_old.is_empty(), "the offer left its old type");
    let under_new: Vec<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_offers_for_service_type", new_type)
        .await;
    assert_eq!(under_new.iter().map(hash_of).collect::<Vec<_>>(), vec![hash_of(&edited_offer)]);
}
