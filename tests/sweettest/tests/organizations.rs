//! Organizations zome tests.
//! Translated from `organizations/organizations.test.ts`.

use holochain::prelude::*;
use holochain::sweettest::*;
use requests_and_offers_sweettest::common::*;

#[tokio::test(flavor = "multi_thread")]
async fn basic_organization_operations() {
    let (conductors, alice, bob) = setup_two_agents_with_alice_as_progenitor().await;

    // Create users. Alice (progenitor) is auto-registered as admin via init callback.
    conductors[0]
        .call::<_, Record>(&alice.zome("users_organizations"), "create_user", sample_user("Alice"))
        .await;
    conductors[1]
        .call::<_, Record>(&bob.zome("users_organizations"), "create_user", sample_user("Bob"))
        .await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let alice_links: Vec<Link> = conductors[0]
        .call(&alice.zome("users_organizations"), "get_agent_user", alice.agent_pubkey().clone())
        .await;
    let alice_user_hash = alice_links[0].target.clone().into_action_hash().unwrap();

    // Register Alice as admin (idempotent since progenitor auto-registration already did this).
    conductors[0]
        .call::<_, bool>(
            &alice.zome("administration"),
            "add_administrator",
            EntityActionHashAgents {
                entity: ENTITY_NETWORK.to_string(),
                entity_original_action_hash: alice_user_hash.clone(),
                agent_pubkeys: vec![alice.agent_pubkey().clone()],
            },
        )
        .await;

    // Alice creates an organization.
    let org_record: Record = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "create_organization",
            sample_organization("Test Org"),
        )
        .await;

    let org_hash = org_record.signed_action.hashed.hash.clone();
    let org: Organization = org_record.entry().to_app_option().unwrap().expect("org entry");
    assert_eq!(org.name, "Test Org");

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Bob reads the organization.
    let org_from_bob: Option<Record> = conductors[1]
        .call(&bob.zome("users_organizations"), "get_latest_organization_record", org_hash.clone())
        .await;
    assert!(org_from_bob.is_some(), "Bob should read the organization");

    // Verify organization status starts as pending.
    let org_status: Option<Status> = conductors[0]
        .call(
            &alice.zome("administration"),
            "get_latest_status_for_entity",
            serde_json::json!({
                "entity": ENTITY_ORGANIZATIONS,
                "entity_original_action_hash": org_hash
            }),
        )
        .await;
    assert_eq!(org_status.unwrap().status_type, "pending");

    // Alice updates the organization.
    let updated_input = sample_organization_described("Test Org", "Updated description");
    let _: Record = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "update_organization",
            serde_json::json!({
                "original_action_hash": org_hash,
                "previous_action_hash": org_record.signed_action.hashed.hash,
                "updated_organization": updated_input
            }),
        )
        .await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let latest: Option<Record> = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "get_latest_organization_record",
            org_hash.clone(),
        )
        .await;
    let latest_org: Organization = latest.clone().unwrap().entry().to_app_option().unwrap().expect("org");
    assert_eq!(latest_org.description, "Updated description");
    assert_eq!(latest_org.name, "Test Org", "the name never changes");

    // A new name is refused, even from its creator: a renamed organisation is a new one.
    let latest_hash = latest.as_ref().map(|r| r.signed_action.hashed.hash.clone()).unwrap();
    let renamed = conductors[0]
        .call_fallible::<_, Record>(
            &alice.zome("users_organizations"),
            "update_organization",
            serde_json::json!({
                "original_action_hash": org_hash,
                "previous_action_hash": latest_hash,
                "updated_organization": sample_organization("Test Org, renamed")
            }),
        )
        .await;
    let reason = format!("{:?}", renamed.expect_err("a rename must be refused"));
    assert!(reason.contains("An organisation's name never changes"), "refused for the name: {reason}");
}

#[tokio::test(flavor = "multi_thread")]
async fn organization_membership_management() {
    let (conductors, alice, bob) = setup_two_agents_with_alice_as_progenitor().await;

    // Create users. Alice (progenitor) is auto-registered as admin via init callback.
    conductors[0]
        .call::<_, Record>(&alice.zome("users_organizations"), "create_user", sample_user("Alice"))
        .await;
    conductors[1]
        .call::<_, Record>(&bob.zome("users_organizations"), "create_user", sample_user("Bob"))
        .await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let alice_links: Vec<Link> = conductors[0]
        .call(&alice.zome("users_organizations"), "get_agent_user", alice.agent_pubkey().clone())
        .await;
    let bob_links: Vec<Link> = conductors[1]
        .call(&bob.zome("users_organizations"), "get_agent_user", bob.agent_pubkey().clone())
        .await;
    let alice_user_hash = alice_links[0].target.clone().into_action_hash().unwrap();
    let bob_user_hash = bob_links[0].target.clone().into_action_hash().unwrap();

    // Accept Alice and Bob's user profiles so they can be org members.
    accept_entity(&conductors[0], &alice, ENTITY_USERS, alice_user_hash.clone()).await;
    accept_entity(&conductors[0], &alice, ENTITY_USERS, bob_user_hash.clone()).await;

    // Alice creates organization.
    let org_record: Record = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "create_organization",
            sample_organization("Member Test Org"),
        )
        .await;
    let org_hash = org_record.signed_action.hashed.hash.clone();

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Accept the organization so membership operations are allowed.
    accept_entity(&conductors[0], &alice, ENTITY_ORGANIZATIONS, org_hash.clone()).await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Bob is invited as a member and accepts (ruling 46).
    invite_and_accept(
        (&conductors[0], &alice),
        "users_organizations",
        "invite_member_to_organization",
        serde_json::json!({
            "organization_original_action_hash": org_hash,
            "user_original_action_hash": bob_user_hash
        }),
        (&conductors[1], &bob),
        &[&alice, &bob],
    )
    .await;

    let members: Vec<Link> = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "get_organization_members_links",
            org_hash.clone(),
        )
        .await;
    // Alice became a member when her organisation was approved; Bob makes it 2.
    assert_eq!(members.len(), 2, "Organization should have two members (Alice + Bob)");

    // Bob leaves the organization.
    let _: bool = conductors[1]
        .call(
            &bob.zome("users_organizations"),
            "leave_organization",
            org_hash.clone(),
        )
        .await;

    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let members_after: Vec<Link> = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "get_organization_members_links",
            org_hash,
        )
        .await;
    // Alice (creator) remains; only Bob left.
    assert_eq!(members_after.len(), 1, "Organization should have one member (Alice) after Bob leaves");
}

#[tokio::test(flavor = "multi_thread")]
async fn organization_tolerates_a_revision_handed_back_as_original() {
    let (conductors, alice, bob) = setup_two_agents_with_alice_as_progenitor().await;

    conductors[0]
        .call::<_, Record>(&alice.zome("users_organizations"), "create_user", sample_user("Alice"))
        .await;
    conductors[1]
        .call::<_, Record>(&bob.zome("users_organizations"), "create_user", sample_user("Bob"))
        .await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let alice_links: Vec<Link> = conductors[0]
        .call(&alice.zome("users_organizations"), "get_agent_user", alice.agent_pubkey().clone())
        .await;
    let alice_user_hash = alice_links[0].target.clone().into_action_hash().unwrap();
    let bob_links: Vec<Link> = conductors[1]
        .call(&bob.zome("users_organizations"), "get_agent_user", bob.agent_pubkey().clone())
        .await;
    let bob_user_hash = bob_links[0].target.clone().into_action_hash().unwrap();

    accept_entity(&conductors[0], &alice, ENTITY_USERS, alice_user_hash.clone()).await;
    accept_entity(&conductors[0], &alice, ENTITY_USERS, bob_user_hash.clone()).await;

    let org_record: Record = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "create_organization",
            sample_organization("Chain Org"),
        )
        .await;
    let org_hash = org_record.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    accept_entity(&conductors[0], &alice, ENTITY_ORGANIZATIONS, org_hash.clone()).await;
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // Two well-formed edits: original stays the Create, previous advances.
    let first: Record = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "update_organization",
            serde_json::json!({
                "original_action_hash": org_hash,
                "previous_action_hash": org_record.signed_action.hashed.hash,
                "updated_organization": sample_organization_described("Chain Org", "edit 1")
            }),
        )
        .await;
    let first_hash = first.signed_action.hashed.hash.clone();
    let second: Record = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "update_organization",
            serde_json::json!({
                "original_action_hash": org_hash,
                "previous_action_hash": first_hash,
                "updated_organization": sample_organization_described("Chain Org", "edit 2")
            }),
        )
        .await;
    let second_hash = second.signed_action.hashed.hash.clone();
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    // The third edit mimics a client that derived "original" from the latest
    // record's original_action_address. In this DNA that field is the previous
    // revision, so after two edits the client hands over the first revision.
    let third = conductors[0]
        .call_fallible::<_, Record>(
            &alice.zome("users_organizations"),
            "update_organization",
            serde_json::json!({
                "original_action_hash": first_hash,
                "previous_action_hash": second_hash,
                "updated_organization": sample_organization_described("Chain Org", "edit 3")
            }),
        )
        .await;
    assert!(
        third.is_ok(),
        "third edit with a revision as original must be accepted: {:?}",
        third.err()
    );
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let latest: Option<Record> = conductors[1]
        .call(
            &bob.zome("users_organizations"),
            "get_latest_organization_record",
            org_hash.clone(),
        )
        .await;
    let latest_org: Organization = latest.unwrap().entry().to_app_option().unwrap().expect("org");
    assert_eq!(latest_org.description, "edit 3", "third edit must be readable from the Create");

    // A member invitation with the same poisoned hash must be accepted, and the
    // accepted membership must land where members are read from.
    let invited = conductors[0]
        .call_fallible::<_, ActionHash>(
            &alice.zome("users_organizations"),
            "invite_member_to_organization",
            serde_json::json!({
                "organization_original_action_hash": first_hash,
                "user_original_action_hash": bob_user_hash
            }),
        )
        .await;
    assert!(
        invited.is_ok(),
        "member invitation with a revision as original must be accepted: {:?}",
        invited.err()
    );
    await_consistency_s(15, [&alice, &bob]).await.unwrap();
    let accepted: bool = conductors[1]
        .call(&bob.zome("administration"), "accept_invitation", invited.unwrap())
        .await;
    assert!(accepted, "Bob accepts the membership");
    await_consistency_s(15, [&alice, &bob]).await.unwrap();

    let members: Vec<Link> = conductors[1]
        .call(
            &bob.zome("users_organizations"),
            "get_organization_members_links",
            org_hash.clone(),
        )
        .await;
    assert!(
        members
            .iter()
            .any(|l| l.target.clone().into_action_hash() == Some(bob_user_hash.clone())),
        "member link must anchor at the Create so Bob is readable from it"
    );
}
