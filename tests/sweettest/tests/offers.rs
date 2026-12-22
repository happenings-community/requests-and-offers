//! Offers zome tests.
//! Translated from `offers-tests/offers.test.ts` and `offers-archive.test.ts`.

use holochain::prelude::*;
use holochain::sweettest::*;
use requests_and_offers_sweettest::common::*;

#[tokio::test(flavor = "multi_thread")]
async fn basic_offer_crud_operations() {
    let (conductors, alice, bob) = setup_two_agents_with_alice_as_progenitor().await;

    // Create users. Alice (progenitor) is auto-registered as admin via init callback.
    conductors[0]
        .call::<_, Record>(&alice.zome("users_organizations"), "create_user", sample_user("Alice"))
        .await;
    conductors[1]
        .call::<_, Record>(&bob.zome("users_organizations"), "create_user", sample_user("Bob"))
        .await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Accept Alice's user profile so she can create offers.
    let alice_links: Vec<Link> = conductors[0]
        .call(&alice.zome("users_organizations"), "get_agent_user", alice.agent_pubkey().clone())
        .await;
    let alice_user_hash = alice_links[0].target.clone().into_action_hash().unwrap();
    accept_entity(&conductors[0], &alice, ENTITY_USERS, alice_user_hash.clone()).await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // A listing names one service type, so Alice creates one first.
    // A progenitor's service type lands approved.
    let st_record: Record = conductors[0]
        .call(
            &alice.zome("service_types"),
            "create_service_type",
            sample_service_type("Web Design"),
        )
        .await;
    let st_hash = st_record.signed_action.hashed.hash.clone();
    let fpf = a_medium(&conductors[0], &alice, "PIF", "Free/Pay it Forward").await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Alice creates an offer.
    let offer_record: Record = conductors[0]
        .call(
            &alice.zome("offers"),
            "create_offer",
            sample_offer("Offering web design help", st_hash.clone(), fpf.clone()),
        )
        .await;

    let offer_hash = offer_record.signed_action.hashed.hash.clone();

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Bob reads the offer.
    let offer_from_bob: Option<Record> = conductors[1]
        .call(&bob.zome("offers"), "get_latest_offer_record", offer_hash.clone())
        .await;
    assert!(offer_from_bob.is_some(), "Bob should read the offer");

    // Get all offers.
    let all_offers: Vec<Record> = conductors[0]
        .call(&alice.zome("offers"), "get_active_offers", ())
        .await;
    assert!(!all_offers.is_empty());

    // Alice updates the offer.
    let mut updated_input = sample_offer("Updated offer title", st_hash.clone(), fpf.clone());
    updated_input.offer.title = "Updated offer title".to_string();
    let _: Record = conductors[0]
        .call(
            &alice.zome("offers"),
            "update_offer",
            serde_json::json!({
                "original_action_hash": offer_hash,
                "previous_action_hash": offer_record.signed_action.hashed.hash,
                "updated_offer": updated_input.offer,
                "service_type_hash": st_hash,
                "medium_of_exchange_hashes": [fpf]
            }),
        )
        .await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let latest: Option<Record> = conductors[0]
        .call(&alice.zome("offers"), "get_latest_offer_record", offer_hash.clone())
        .await;
    let updated_offer: Offer = latest.unwrap().entry().to_app_option().unwrap().expect("entry");
    assert_eq!(updated_offer.title, "Updated offer title");

    // The list endpoints resolve each link target to its latest revision, so the
    // edit shows on both lists. UserOffers stays anchored at the Create, so this
    // is the list that only the resolve can get right.
    let active: Vec<Record> = conductors[0]
        .call(&alice.zome("offers"), "get_active_offers", ())
        .await;
    let mine: Vec<Record> = conductors[0]
        .call(&alice.zome("offers"), "get_user_offers", alice_user_hash)
        .await;
    for (list, listed) in [("get_active_offers", active), ("get_user_offers", mine)] {
        let titles: Vec<String> = listed
            .iter()
            .map(|record| record.entry().to_app_option::<Offer>().unwrap().unwrap().title)
            .collect();
        assert_eq!(titles, vec!["Updated offer title".to_string()], "{list}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn offer_archive_remove_and_restore() {
    let (conductors, alice, bob) = setup_two_agents_with_alice_as_progenitor().await;

    // Create user. Alice (progenitor) is auto-registered as admin via init callback.
    conductors[0]
        .call::<_, Record>(&alice.zome("users_organizations"), "create_user", sample_user("Alice"))
        .await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Accept Alice's user profile so she can create offers.
    let alice_links: Vec<Link> = conductors[0]
        .call(&alice.zome("users_organizations"), "get_agent_user", alice.agent_pubkey().clone())
        .await;
    let alice_user_hash = alice_links[0].target.clone().into_action_hash().unwrap();
    accept_entity(&conductors[0], &alice, ENTITY_USERS, alice_user_hash).await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // A listing names one service type.
    let st_record: Record = conductors[0]
        .call(
            &alice.zome("service_types"),
            "create_service_type",
            sample_service_type("Archival Services"),
        )
        .await;
    let st_hash = st_record.signed_action.hashed.hash.clone();
    let fpf = a_medium(&conductors[0], &alice, "PIF", "Free/Pay it Forward").await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Alice creates an offer.
    let offer_record: Record = conductors[0]
        .call(
            &alice.zome("offers"),
            "create_offer",
            sample_offer("Offer to archive", st_hash.clone(), fpf.clone()),
        )
        .await;
    let offer_hash = offer_record.signed_action.hashed.hash.clone();

    // An edit that names another status leaves the status alone: archiving and
    // removing have their own calls and rules (stewarding step 3).
    let archived_offer = OfferData {
        title: "Offer to archive".to_string(),
        status: "Archived".to_string(),
        ..sample_offer("x", st_hash.clone(), fpf.clone()).offer
    };
    let _: Record = conductors[0]
        .call(
            &alice.zome("offers"),
            "update_offer",
            serde_json::json!({
                "original_action_hash": offer_hash,
                "previous_action_hash": offer_record.signed_action.hashed.hash,
                "updated_offer": archived_offer,
                "service_type_hash": st_hash,
                "medium_of_exchange_hashes": [fpf]
            }),
        )
        .await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let archived: Option<Record> = conductors[0]
        .call(&alice.zome("offers"), "get_latest_offer_record", offer_hash.clone())
        .await;
    let archived_offer: Offer =
        archived.unwrap().entry().to_app_option().unwrap().expect("entry");
    assert_eq!(
        archived_offer.status, "Active",
        "update_offer does not change the status"
    );

    // archive_offer moves the listing onto the archived path, and the archived
    // list resolves it to its latest revision like every other list.
    let _: bool = conductors[0]
        .call(&alice.zome("offers"), "archive_offer", offer_hash.clone())
        .await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let archived_list: Vec<Record> = conductors[0]
        .call(&alice.zome("offers"), "get_archived_offers", ())
        .await;
    assert_eq!(archived_list.len(), 1, "one archived offer");
    let listed: Offer = archived_list[0].entry().to_app_option().unwrap().expect("entry");
    assert_eq!(listed.status, "Archived");

    // Remove the offer: a new revision, nothing erased (ruling 51).
    let removed: Record = conductors[0]
        .call(
            &alice.zome("offers"),
            "remove_offer",
            serde_json::json!({ "original_action_hash": offer_hash, "reason": null }),
        )
        .await;
    let removed: Offer = removed.entry().to_app_option().unwrap().expect("entry");
    assert_eq!(removed.status, "Removed");

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Still readable, as removed, with who removed it on its record.
    let after: Option<Record> = conductors[1]
        .call(&bob.zome("offers"), "get_latest_offer_record", offer_hash.clone())
        .await;
    let after: Offer = after.expect("a removed offer is still read").entry().to_app_option().unwrap().expect("entry");
    assert_eq!(after.status, "Removed");

    // Out of every public list, archived included.
    let archived_after: Vec<Record> = conductors[1]
        .call(&bob.zome("offers"), "get_archived_offers", ())
        .await;
    assert!(archived_after.is_empty(), "a removed offer is not in the archived list");

    // Restored by its creator, who removed it: active again.
    let restored: Record = conductors[0]
        .call(
            &alice.zome("offers"),
            "restore_offer",
            serde_json::json!({ "original_action_hash": offer_hash, "reason": "Posted again" }),
        )
        .await;
    let restored: Offer = restored.entry().to_app_option().unwrap().expect("entry");
    assert_eq!(restored.status, "Active");
}

/// Archiving through a revision hash, the hash a client holds once a listing has
/// been edited, must leave the listing Archived wherever it is read from the root.
/// Before the fix the archive's update link hung off the revision, so reads from the
/// root (get_my_listings, get_latest_offer_record) still found the edit as newest and
/// reported the listing Active.
#[tokio::test(flavor = "multi_thread")]
async fn offer_archived_through_an_edited_revision_reads_archived_from_the_root() {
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
        .call(&alice.zome("service_types"), "create_service_type", sample_service_type("Edited then archived"))
        .await;
    let st_hash = st_record.signed_action.hashed.hash.clone();
    // A listing names at least one medium of exchange (#234).
    let fpf = a_medium(&conductors[0], &alice, "PIF", "Free/Pay it Forward").await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let created: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Before the edit", st_hash.clone(), fpf.clone()))
        .await;
    let root = created.signed_action.hashed.hash.clone();

    // An edit, so the listing's latest revision is no longer its root.
    let edited_input = sample_offer("After the edit", st_hash.clone(), fpf.clone());
    let edited: Record = conductors[0]
        .call(
            &alice.zome("offers"),
            "update_offer",
            serde_json::json!({
                "original_action_hash": root,
                "previous_action_hash": root,
                "updated_offer": edited_input.offer,
                "service_type_hash": st_hash,
                "medium_of_exchange_hashes": [fpf]
            }),
        )
        .await;
    let revision = edited.signed_action.hashed.hash.clone();
    assert_ne!(revision, root, "the edit is a new revision");
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Archived through the revision hash, as the interface does.
    let _: bool = conductors[0]
        .call(&alice.zome("offers"), "archive_offer", revision.clone())
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let latest: Option<Record> = conductors[0]
        .call(&alice.zome("offers"), "get_latest_offer_record", root.clone())
        .await;
    let latest: Offer = latest.expect("found from the root").entry().to_app_option().unwrap().expect("entry");
    assert_eq!(latest.status, "Archived", "read from the root, the listing is archived");

    let mine: Vec<Record> = conductors[0]
        .call(&alice.zome("offers"), "get_my_listings", alice_user_hash)
        .await;
    assert_eq!(mine.len(), 1, "one listing of mine");
    let mine: Offer = mine[0].entry().to_app_option().unwrap().expect("entry");
    assert_eq!(mine.status, "Archived", "get_my_listings reports it archived");
}
