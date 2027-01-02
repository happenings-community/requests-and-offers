//! Every link type has a rule (#234), at the validation level.
//!
//! Mallory runs a modified client: her conductor carries the `forge` zome,
//! which writes links by type index past every coordinator rule. The
//! integrity zomes are the same as everyone else's, so a link her own
//! conductor refuses never reaches the network. Each case names, in its doc
//! comment, the change that makes it go red. Each case runs alone, one per
//! process.

use holochain::prelude::*;
use holochain::sweettest::*;
use requests_and_offers_sweettest::common::*;

// ── Helpers ─────────────────────────────────────────────────────────────────

async fn user_of(conductor: &SweetConductor, cell: &SweetCell) -> ActionHash {
    let links: Vec<Link> = conductor
        .call(
            &cell.zome("users_organizations"),
            "get_agent_user",
            cell.agent_pubkey().clone(),
        )
        .await;
    links[0].target.clone().into_action_hash().unwrap()
}

/// Everyone creates a profile; Alice, the progenitor, is the administrator
/// and accepts everyone. Returns each agent's user hash in conductor order.
async fn everyone_accepted(conductors: &SweetConductorBatch, cells: &[&SweetCell]) -> Vec<ActionHash> {
    for (i, cell) in cells.iter().enumerate() {
        conductors[i]
            .call::<_, Record>(
                &cell.zome("users_organizations"),
                "create_user",
                sample_user(format!("Agent {i}")),
            )
            .await;
    }
    await_consistency_s(15, cells.iter().copied()).await.unwrap();
    let mut users = Vec::new();
    for (i, cell) in cells.iter().enumerate() {
        users.push(user_of(&conductors[i], cell).await);
    }
    for user in &users[1..] {
        accept_entity(&conductors[0], cells[0], ENTITY_USERS, user.clone()).await;
    }
    await_consistency_s(15, cells.iter().copied()).await.unwrap();
    users
}

async fn zome_index(conductor: &SweetConductor, mallory: &SweetCell, name: &str) -> u8 {
    let names: Vec<String> = conductor
        .call(&mallory.zome("forge"), "integrity_zome_names", ())
        .await;
    names
        .iter()
        .position(|n| n == name)
        .unwrap_or_else(|| panic!("{name} is not an integrity zome; got {names:?}")) as u8
}

async fn path_hash(conductor: &SweetConductor, mallory: &SweetCell, path: &str) -> EntryHash {
    conductor
        .call(&mallory.zome("forge"), "forge_path_hash", path.to_string())
        .await
}

/// Mallory's member grant, read from her own grants.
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

fn reason<T, E: std::fmt::Debug>(outcome: Result<T, E>) -> Result<T, String> {
    outcome.map_err(|e| format!("{e:?}"))
}

async fn forge_link(
    conductor: &SweetConductor,
    mallory: &SweetCell,
    base: AnyLinkableHash,
    target: AnyLinkableHash,
    zome_index: u8,
    link_type: u8,
    tag: Vec<u8>,
) -> Result<ActionHash, String> {
    reason(
        conductor
            .call_fallible::<_, ActionHash>(
                &mallory.zome("forge"),
                "forge_link",
                serde_json::json!({
                    "base": base,
                    "target": target,
                    "zome_index": zome_index,
                    "link_type": link_type,
                    "tag": tag,
                }),
            )
            .await,
    )
}

async fn forge_delete_link(
    conductor: &SweetConductor,
    mallory: &SweetCell,
    create_link_hash: ActionHash,
) -> Result<ActionHash, String> {
    reason(
        conductor
            .call_fallible::<_, ActionHash>(&mallory.zome("forge"), "forge_delete_link", create_link_hash)
            .await,
    )
}

/// The links of one type from a base, read through the forge.
async fn links_of(
    conductor: &SweetConductor,
    mallory: &SweetCell,
    base: AnyLinkableHash,
    zome_index: u8,
    link_type: u8,
) -> Vec<Link> {
    conductor
        .call(
            &mallory.zome("forge"),
            "forge_get_links",
            serde_json::json!({ "base": base, "zome_index": zome_index, "link_type": link_type }),
        )
        .await
}

/// A user's latest status record, and the link to their status chain's first record.
async fn status_record(conductor: &SweetConductor, cell: &SweetCell, user: &ActionHash) -> Record {
    let status: Option<Record> = conductor
        .call(
            &cell.zome("administration"),
            "get_latest_status_record_for_entity",
            serde_json::json!({ "entity": ENTITY_USERS, "entity_original_action_hash": user }),
        )
        .await;
    status.expect("a user has a status")
}

fn status_type(record: &Record) -> String {
    let status: Status = record.entry().to_app_option().unwrap().expect("a status entry");
    status.status_type
}

async fn status_link(conductor: &SweetConductor, cell: &SweetCell, user: &ActionHash) -> Link {
    conductor
        .call(
            &cell.zome("administration"),
            "get_entity_status_link",
            serde_json::json!({ "entity": ENTITY_USERS, "entity_original_action_hash": user }),
        )
        .await
}

fn refused(outcome: &Result<ActionHash, String>, expected: &str, what: &str) {
    match outcome {
        Ok(hash) => panic!("{what} should be refused, but was written as {hash}"),
        Err(text) => assert!(
            text.contains(expected),
            "{what} should be refused with {expected:?}; got {text}"
        ),
    }
}

/// Mallory writes an entry of the given type with the bytes as given.
async fn forge_entry<E: TryInto<SerializedBytes>>(
    conductor: &SweetConductor,
    mallory: &SweetCell,
    zome_index: u8,
    entry_index: u8,
    entry: E,
) -> Result<ActionHash, String>
where
    E::Error: std::fmt::Debug,
{
    let bytes: SerializedBytes = entry.try_into().expect("the entry should serialize");
    reason(
        conductor
            .call_fallible(
                &mallory.zome("forge"),
                "forge_entry",
                serde_json::json!({
                    "zome_index": zome_index,
                    "entry_index": entry_index,
                    "entry": bytes,
                }),
            )
            .await,
    )
}

async fn forge_tombstone(conductor: &SweetConductor, mallory: &SweetCell, hash: ActionHash) -> Result<ActionHash, String> {
    reason(
        conductor
            .call_fallible::<_, ActionHash>(&mallory.zome("forge"), "forge_delete", hash)
            .await,
    )
}

/// Mirror of `ServiceTypeStatus` in `service_types_integrity`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ServiceTypeStatus {
    service_type: ActionHash,
    state: String,
    grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(ServiceTypeStatus);

/// `ServiceTypeStatus` is the second entry type of `service_types_integrity`.
const SERVICE_TYPE_STATUS: u8 = 1;

// ── Link type indexes, from the integrity zomes' enums ──────────────────────

/// `users_organizations_integrity::LinkTypes`.
const ALL_USERS: u8 = 1;
const MY_USER: u8 = 2;
/// `offers_integrity::LinkTypes`.
const ALL_OFFERS: u8 = 1;
/// `service_types_integrity::LinkTypes`.
const ALL_SERVICE_TYPES: u8 = 1;
const USER_TO_SERVICE_TYPE: u8 = 7;

// ── Cases ───────────────────────────────────────────────────────────────────

/// A service type is approved when the approved status path links to it, and
/// readers trust that link. Mallory, an accepted member, suggests one and
/// then tries to approve it herself, past the coordinator: with an empty tag,
/// and with her own member grant in the tag. Both are refused. Alice, the
/// administrator, approves it through the app, and it is approved.
///
/// Red: in `service_types_integrity/src/links.rs`, return `Valid` for the
/// approved path instead of checking the grant in the tag.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_names_an_administrators_grant() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;

    let suggestion: Record = conductors[1]
        .call(&mallory.zome("service_types"), "suggest_service_type", sample_service_type("Mallory's"))
        .await;
    let suggestion = suggestion.action_address().clone();
    let service_types = zome_index(&conductors[1], &mallory, "service_types_integrity").await;
    let approved = path_hash(&conductors[1], &mallory, "service_types.status.approved").await;

    let no_grant = forge_link(
        &conductors[1],
        &mallory,
        approved.clone().into(),
        suggestion.clone().into(),
        service_types,
        ALL_SERVICE_TYPES,
        vec![],
    )
    .await;
    refused(&no_grant, "does not carry a grant", "an approval link with no grant");

    let hers = member_grant(&conductors[1], &mallory).await;
    let member_grant = forge_link(
        &conductors[1],
        &mallory,
        approved.into(),
        suggestion.clone().into(),
        service_types,
        ALL_SERVICE_TYPES,
        hers.get_raw_39().to_vec(),
    )
    .await;
    refused(&member_grant, "does not cover Administer", "an approval link with a member's grant");

    await_consistency_s(30, [alice, &mallory]).await.unwrap();
    let _: () = conductors[0]
        .call(&alice.zome("service_types"), "approve_service_type", suggestion.clone())
        .await;
    await_consistency_s(30, [alice, &mallory]).await.unwrap();
    let is_approved: bool = conductors[0]
        .call(&alice.zome("service_types"), "is_service_type_approved", suggestion)
        .await;
    assert!(is_approved, "the administrator's approval, with her grant, is written");
}

/// A link's base, target and tag are what its type declares. Mallory writes
/// an `AllUsers` link with text in its tag, one whose base is not the
/// `users` path, and one whose target is a service type rather than a user;
/// and an `AllOffers` link, a type nothing writes. All refused.
///
/// Red: in `utils/src/links.rs`, make `check_empty_tag` return `Ok(())`, or
/// `check_end` accept any end.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_has_the_shape_its_type_declares() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;
    let hers = users[1].clone();
    let users_organizations = zome_index(&conductors[1], &mallory, "users_organizations_integrity").await;
    let offers = zome_index(&conductors[1], &mallory, "offers_integrity").await;
    let users_path = path_hash(&conductors[1], &mallory, "users").await;

    let with_text = forge_link(
        &conductors[1],
        &mallory,
        users_path.clone().into(),
        hers.clone().into(),
        users_organizations,
        ALL_USERS,
        b"meet at the usual place".to_vec(),
    )
    .await;
    refused(&with_text, "tag must be empty", "a link carrying text in its tag");

    let wrong_base = forge_link(
        &conductors[1],
        &mallory,
        hers.clone().into(),
        hers.clone().into(),
        users_organizations,
        ALL_USERS,
        vec![],
    )
    .await;
    refused(&wrong_base, "must be one of its named paths", "an AllUsers link from a record");

    let offers_path = path_hash(&conductors[1], &mallory, "offers").await;
    let wrong_path = forge_link(
        &conductors[1],
        &mallory,
        offers_path.clone().into(),
        hers.clone().into(),
        users_organizations,
        ALL_USERS,
        vec![],
    )
    .await;
    refused(&wrong_path, "must be one of: users", "an AllUsers link from another path");

    let suggestion: Record = conductors[1]
        .call(&mallory.zome("service_types"), "suggest_service_type", sample_service_type("Not a user"))
        .await;
    let wrong_target = forge_link(
        &conductors[1],
        &mallory,
        users_path.into(),
        suggestion.action_address().clone().into(),
        users_organizations,
        ALL_USERS,
        vec![],
    )
    .await;
    refused(&wrong_target, "must be a user", "an AllUsers link to a service type");

    let unused = forge_link(
        &conductors[1],
        &mallory,
        offers_path.into(),
        hers.clone().into(),
        offers,
        ALL_OFFERS,
        vec![],
    )
    .await;
    refused(&unused, "nothing writes this link type", "an AllOffers link");

    // Closed after Aria's read: nothing writes a user's link to a service type.
    let service_types = zome_index(&conductors[1], &mallory, "service_types_integrity").await;
    let skill = forge_link(
        &conductors[1],
        &mallory,
        hers.clone().into(),
        suggestion.action_address().clone().into(),
        service_types,
        USER_TO_SERVICE_TYPE,
        vec![],
    )
    .await;
    refused(&skill, "nothing writes this link type", "a UserToServiceType link");
}

/// A link that hangs from a record is written by that record's author.
/// Mallory links her own agent key to Alice's user as `MyUser`, and lists
/// Alice's user under the `users` path as `AllUsers`. Both refused. Her own
/// `MyUser` link, written when she registered, stands.
///
/// Red: in `users_organizations_integrity/src/links.rs`, make `MyUser` and
/// `AllUsers` `Writer::Open`.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_hangs_from_its_authors_record() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;
    let alices = users[0].clone();
    let users_organizations = zome_index(&conductors[1], &mallory, "users_organizations_integrity").await;

    let my_user = forge_link(
        &conductors[1],
        &mallory,
        mallory.agent_pubkey().clone().into(),
        alices.clone().into(),
        users_organizations,
        MY_USER,
        vec![],
    )
    .await;
    // A `MyUser` link meets dev's identity-link rule (#473) first, which says why in its own words.
    refused(&my_user, "a MyUser link must point to a User its author wrote", "Mallory claiming Alice's profile as hers");

    let users_path = path_hash(&conductors[1], &mallory, "users").await;
    let all_users = forge_link(
        &conductors[1],
        &mallory,
        users_path.into(),
        alices.into(),
        users_organizations,
        ALL_USERS,
        vec![],
    )
    .await;
    refused(&all_users, "only the author of the link's target", "Mallory listing Alice's profile");

    let hers: Vec<Link> = conductors[1]
        .call(
            &mallory.zome("forge"),
            "forge_get_links",
            serde_json::json!({
                "base": AnyLinkableHash::from(mallory.agent_pubkey().clone()),
                "zome_index": users_organizations,
                "link_type": MY_USER,
            }),
        )
        .await;
    assert_eq!(hers.len(), 1, "Mallory's own MyUser link, written at registration, stands");
}

/// A link type that nothing tombstones refuses every tombstone, even from
/// the link's own author. Mallory tries to tombstone her own `MyUser` link,
/// which dev's identity-link rule (#473) refuses first, and her own `AllUsers`
/// link, which reaches the link rules. Both refused.
///
/// Red: in `utils/src/links.rs`, make `check_tombstone` pass `Tombstone::Never`
/// (the `AllUsers` tombstone is then written).
#[tokio::test(flavor = "multi_thread")]
async fn a_link_nothing_tombstones_is_never_tombstoned() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let users_organizations = zome_index(&conductors[1], &mallory, "users_organizations_integrity").await;

    let hers: Vec<Link> = conductors[1]
        .call(
            &mallory.zome("forge"),
            "forge_get_links",
            serde_json::json!({
                "base": AnyLinkableHash::from(mallory.agent_pubkey().clone()),
                "zome_index": users_organizations,
                "link_type": MY_USER,
            }),
        )
        .await;
    let link = hers.first().expect("Mallory's MyUser link").create_link_hash.clone();

    let tombstone = reason(
        conductors[1]
            .call_fallible::<_, ActionHash>(&mallory.zome("forge"), "forge_delete_link", link)
            .await,
    );
    refused(&tombstone, "are never deleted", "a tombstone of a MyUser link");

    let users_path = path_hash(&conductors[1], &mallory, "users").await;
    let listed: Vec<Link> = conductors[1]
        .call(
            &mallory.zome("forge"),
            "forge_get_links",
            serde_json::json!({
                "base": AnyLinkableHash::from(users_path),
                "zome_index": users_organizations,
                "link_type": ALL_USERS,
            }),
        )
        .await;
    let own = listed
        .iter()
        .find(|l| &l.author == mallory.agent_pubkey())
        .expect("Mallory's own AllUsers link, written at registration")
        .create_link_hash
        .clone();
    let tombstone = reason(
        conductors[1]
            .call_fallible::<_, ActionHash>(&mallory.zome("forge"), "forge_delete_link", own)
            .await,
    );
    refused(&tombstone, "never tombstoned", "a tombstone of her own AllUsers link");
}

/// A decision on a service type is a status entry that carries an
/// administrator's grant. Mallory forges one approving her own suggestion,
/// with no grant and with her member grant. Both refused, and the suggestion
/// stays pending.
///
/// Red: in `utils/src/links.rs`, make `check_catalogue_status` return `Valid`
/// without `check_act`.
#[tokio::test(flavor = "multi_thread")]
async fn a_decision_needs_an_administrators_grant() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let suggestion: Record = conductors[1]
        .call(&mallory.zome("service_types"), "suggest_service_type", sample_service_type("Mallory's"))
        .await;
    let suggestion = suggestion.action_address().clone();
    let service_types = zome_index(&conductors[1], &mallory, "service_types_integrity").await;
    let hers = member_grant(&conductors[1], &mallory).await;

    for (grant, what) in [(None, "no grant"), (Some(hers), "a member's grant")] {
        let forged = forge_entry(
            &conductors[1],
            &mallory,
            service_types,
            SERVICE_TYPE_STATUS,
            ServiceTypeStatus { service_type: suggestion.clone(), state: "Approved".into(), grant },
        )
        .await;
        refused(&forged, "is a role act", &format!("an approval with {what}"));
    }

    let state: String = conductors[1]
        .call(&mallory.zome("service_types"), "get_service_type_status", suggestion)
        .await;
    assert_eq!(state, "pending");
}

/// A service type is shared, so nobody tombstones it, not even its author.
/// Mallory tries to tombstone her own suggestion: refused. Alice, the
/// administrator, retires it through its status instead: it reads as
/// retired and leaves the pending list.
///
/// Red: in `service_types_integrity/src/lib.rs`, return `Valid` from both
/// the `DeleteEntry` arm and the `FlatOp::Delete` arm for a service type. A
/// tombstone is refused if either of its ops is, so either arm alone stays
/// green.
#[tokio::test(flavor = "multi_thread")]
async fn a_shared_item_is_retired_never_tombstoned() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let suggestion: Record = conductors[1]
        .call(&mallory.zome("service_types"), "suggest_service_type", sample_service_type("Mallory's"))
        .await;
    let suggestion = suggestion.action_address().clone();

    let tombstone = forge_tombstone(&conductors[1], &mallory, suggestion.clone()).await;
    refused(&tombstone, "never tombstoned", "a tombstone of a service type by its own author");

    await_consistency_s(30, [alice, &mallory]).await.unwrap();
    let _: ActionHash = conductors[0]
        .call(&alice.zome("service_types"), "delete_service_type", suggestion.clone())
        .await;
    await_consistency_s(30, [alice, &mallory]).await.unwrap();
    let state: String = conductors[0]
        .call(&alice.zome("service_types"), "get_service_type_status", suggestion.clone())
        .await;
    assert_eq!(state, "retired");
    let pending: Vec<Record> = conductors[0]
        .call(&alice.zome("service_types"), "get_pending_service_types", ())
        .await;
    assert!(!pending.iter().any(|r| r.action_address() == &suggestion), "a retired service type leaves the pending list");
}

/// A request is never tombstoned, by anyone: it is removed instead (ruling 51).
/// Mallory tries to tombstone Alice's: refused. Alice removes her own, and it is
/// still read, as removed.
///
/// Red: in `requests_integrity/src/lib.rs`, return `Valid` instead of
/// `refuse_listing_tombstone` for the delete ops.
#[tokio::test(flavor = "multi_thread")]
async fn a_listing_is_removed_never_tombstoned() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let gardening = a_service_type(&conductors[0], alice, "Gardening").await;
    let fpf = a_medium(&conductors[0], alice, "PIF", "Free/Pay it Forward").await;
    let request: Record = conductors[0]
        .call(&alice.zome("requests"), "create_request", sample_request("Alice's", gardening, fpf.clone()))
        .await;
    let request = request.action_address().clone();
    await_consistency_s(30, [alice, &mallory]).await.unwrap();

    let tombstone = forge_tombstone(&conductors[1], &mallory, request.clone()).await;
    refused(&tombstone, "requests are removed, never deleted", "Mallory tombstoning Alice's request");

    let _: Record = conductors[0]
        .call(
            &alice.zome("requests"),
            "remove_request",
            serde_json::json!({ "original_action_hash": request, "reason": null }),
        )
        .await;
    await_consistency_s(30, [alice, &mallory]).await.unwrap();
    let kept: Option<Record> = conductors[1]
        .call(&mallory.zome("requests"), "get_latest_request_record", request)
        .await;
    let kept: Request = kept.expect("still read").entry().to_app_option().unwrap().expect("entry");
    assert_eq!(kept.status, "Removed", "removed, not erased");
}


/// A status is read from its own chain: the newest revision, by when it was written.
/// Mallory, suspended, tries past the app to read as accepted again. She links Bob's
/// acceptance into her status chain: refused, a `StatusUpdates` link points only at a
/// revision of the chain it starts at. She links her own old acceptance again:
/// refused, a revision is linked by its author, and Alice wrote it (the newest-revision
/// read, which also makes a relink change nothing, is tested in
/// `the_first_administrator_seat_never_reopens`). And none of the status links can be
/// tombstoned: not Bob's
/// `EntityStatus` link, nor his entry in the accepted index, nor an `AllStatuses` link.
/// The accepted index keeps Mallory's entry, and the accepted list leaves her out: it
/// asks each entity's status.
///
/// Mallory with a modified client.
///
/// **To make it go red:**
/// - let `validate_create_link_status_updates` accept any two statuses: Bob's
///   acceptance is linked into her chain;
/// - drop the author check from `validate_create_link_status_updates`: her relink of
///   Alice's revision is written;
/// - drop any of the three `IndexTombstoneRefused` arms: that tombstone is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_status_is_read_from_its_own_chain_and_its_links_stay() {
    const STATUS_UPDATES: u8 = 2;
    const ALL_STATUSES: u8 = 3;
    const ACCEPTED_ENTITY: u8 = 5;
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let (bobs, hers) = (users[1].clone(), users[2].clone());
    let administration = zome_index(&conductors[2], &mallory, "administration_integrity").await;

    let her_acceptance = status_record(&conductors[2], &mallory, &hers).await;
    assert_eq!(status_type(&her_acceptance), "accepted");
    suspend_entity(&conductors[0], alice, ENTITY_USERS, hers.clone(), "Under review").await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    assert_eq!(status_type(&status_record(&conductors[0], alice, &hers).await), "suspended indefinitely");
    let her_root = status_link(&conductors[2], &mallory, &hers).await.target;

    // Bob's acceptance, linked into her chain: refused.
    let bobs_acceptance = status_record(&conductors[2], &mallory, &bobs).await;
    let borrowed = forge_link(
        &conductors[2],
        &mallory,
        her_root.clone(),
        bobs_acceptance.action_address().clone().into(),
        administration,
        STATUS_UPDATES,
        vec![],
    )
    .await;
    refused(&borrowed, "StatusUpdates link points at an update of the record it starts at", "another member's acceptance linked into her status chain");

    // Her own old acceptance, linked again by her: refused, Alice wrote it.
    let relinked = forge_link(
        &conductors[2],
        &mallory,
        her_root,
        her_acceptance.action_address().clone().into(),
        administration,
        STATUS_UPDATES,
        vec![],
    )
    .await;
    refused(&relinked, "StatusUpdates link is written by the author of the update it points at", "a revision relinked by someone other than its author");

    // None of the status links can be tombstoned.
    let bobs_pointer = status_link(&conductors[2], &mallory, &bobs).await;
    let gone = forge_delete_link(&conductors[2], &mallory, bobs_pointer.create_link_hash).await;
    refused(&gone, "EntityStatus links are never tombstoned", "Bob's status link tombstoned");

    let accepted_path = path_hash(&conductors[2], &mallory, "users.status.accepted").await;
    let index = links_of(&conductors[2], &mallory, accepted_path.into(), administration, ACCEPTED_ENTITY).await;
    let bobs_entry = index.iter().find(|link| link.target == bobs.clone().into()).expect("Bob is in the accepted index");
    let gone = forge_delete_link(&conductors[2], &mallory, bobs_entry.create_link_hash.clone()).await;
    refused(&gone, "AcceptedEntity links are never tombstoned", "Bob's entry in the accepted index tombstoned");
    assert!(
        index.iter().any(|link| link.target == hers.clone().into()),
        "the index keeps Mallory's entry: it records that she was accepted"
    );

    let statuses_path = path_hash(&conductors[2], &mallory, "users.status").await;
    let all = links_of(&conductors[2], &mallory, statuses_path.into(), administration, ALL_STATUSES).await;
    let gone = forge_delete_link(&conductors[2], &mallory, all[0].create_link_hash.clone()).await;
    refused(&gone, "AllStatuses links are never tombstoned", "an AllStatuses link tombstoned");

    // The honest reads.
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let bob_accepted: bool = conductors[0]
        .call(
            &alice.zome("administration"),
            "check_if_entity_is_accepted",
            serde_json::json!({ "entity": ENTITY_USERS, "entity_original_action_hash": bobs }),
        )
        .await;
    assert!(bob_accepted, "Bob is accepted");
    let accepted: Vec<Link> = conductors[0]
        .call(&alice.zome("administration"), "get_accepted_entities", ENTITY_USERS.to_string())
        .await;
    assert!(accepted.iter().any(|link| link.target == bobs.clone().into()), "Bob is on the accepted list");
    assert!(
        !accepted.iter().any(|link| link.target == hers.clone().into()),
        "Mallory, suspended, is not: the list asks each entity's status"
    );
}

/// An entity has one status chain: the first one written for it. Mallory, suspended,
/// starts a fresh "pending" chain for her own profile past the app and points her
/// profile at it. Both are valid (an entity's author writes its first status), and
/// she still reads suspended: readers take the earliest chain. An `EntityStatus` link
/// must point at a status's first record, from the entity that status names; and an
/// `AllStatuses` link at a status's first record.
///
/// Mallory with a modified client.
///
/// **To make it go red:** let `status_root_of` take the latest first record (or the
/// first link `get_links` returns): her fresh chain reads pending.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_status_chain_does_not_escape_a_suspension() {
    const ALL_STATUSES: u8 = 3;
    const ENTITY_STATUS: u8 = 4;
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let (bobs, hers) = (users[1].clone(), users[2].clone());
    let administration = zome_index(&conductors[2], &mallory, "administration_integrity").await;
    let her_acceptance = status_record(&conductors[2], &mallory, &hers).await;
    suspend_entity(&conductors[0], alice, ENTITY_USERS, hers.clone(), "Under review").await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    let fresh = forge_entry(
        &conductors[2],
        &mallory,
        administration,
        0,
        Status { status_type: "pending".into(), reason: None, suspended_until: None, grant: None, entity: Some(hers.clone()) },
    )
    .await
    .expect("an entity's author may write a first status for it");
    forge_link(&conductors[2], &mallory, hers.clone().into(), fresh.clone().into(), administration, ENTITY_STATUS, vec![])
        .await
        .expect("and point their profile at it");
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    assert_eq!(
        status_type(&status_record(&conductors[0], alice, &hers).await),
        "suspended indefinitely",
        "the first chain written for her stands"
    );

    let at_a_revision = forge_link(
        &conductors[2],
        &mallory,
        hers.clone().into(),
        her_acceptance.action_address().clone().into(),
        administration,
        ENTITY_STATUS,
        vec![],
    )
    .await;
    refused(&at_a_revision, "An EntityStatus link points at a status's first record, not a revision", "a status link to a revision");
    let from_another = forge_link(&conductors[2], &mallory, bobs.clone().into(), fresh.clone().into(), administration, ENTITY_STATUS, vec![]).await;
    refused(&from_another, "An EntityStatus link starts at the record its status names", "Bob's profile pointed at her status");
    let statuses_path = path_hash(&conductors[2], &mallory, "users.status").await;
    let not_a_status = forge_link(&conductors[2], &mallory, statuses_path.into(), hers.clone().into(), administration, ALL_STATUSES, vec![]).await;
    refused(&not_a_status, "An AllStatuses link points at a status's first record", "an AllStatuses link to a profile");
}

/// Nobody raises their own profile (validation, rule 8). Alice makes Mallory an
/// administrator, then suspends her: her admin grant stays on the DHT, and validation
/// cannot see that it was revoked. Past the app, Mallory writes her own profile back to
/// accepted on that grant: refused, as only someone else accepts a profile. So is a
/// temporary suspension of her own, which would lapse into accepted. She stays
/// suspended, and not accepted.
///
/// Mallory with a modified client.
///
/// **To make it go red:** drop the own-profile check from `validate_status`
/// (`administration_integrity/src/status.rs`): her reinstatement is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_suspended_administrator_cannot_reinstate_themselves() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let hers = users[2].clone();
    let everyone = [alice, bob, &mallory];
    invite_administrator((&conductors[0], alice), &hers, (&conductors[2], &mallory), &everyone).await;
    let grants: Vec<Record> = conductors[2]
        .call(&mallory.zome("administration"), "get_agent_grants", mallory.agent_pubkey().clone())
        .await;
    let her_admin = grants
        .into_iter()
        .find(|r| r.entry().to_app_option::<RoleGrant>().unwrap().is_some_and(|g| g.role == "admin"))
        .expect("Mallory holds an admin grant")
        .action_address()
        .clone();
    suspend_entity(&conductors[0], alice, ENTITY_USERS, hers.clone(), "Under review").await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let suspension = status_record(&conductors[2], &mallory, &hers).await;
    assert_eq!(status_type(&suspension), "suspended indefinitely");

    let raise = |status_type: &str, reason: Option<String>, suspended_until: Option<i64>| {
        serde_json::json!({
            "original_action_hash": suspension.action_address(),
            "entry": SerializedBytes::try_from(Status {
                status_type: status_type.into(),
                reason,
                suspended_until,
                grant: Some(her_admin.clone()),
                entity: Some(hers.clone()),
            })
            .unwrap(),
        })
    };
    let reinstated = conductors[2]
        .call_fallible::<_, ActionHash>(&mallory.zome("forge"), "forge_update", raise("accepted", None, None))
        .await
        .map_err(|e| format!("{e:?}"));
    refused(&reinstated, "only by someone else", "an administrator accepting their own profile");
    let a_day_on = Timestamp::now().as_micros() + 86_400_000_000;
    let lapsing = conductors[2]
        .call_fallible::<_, ActionHash>(
            &mallory.zome("forge"),
            "forge_update",
            raise("suspended temporarily", Some("A break".into()), Some(a_day_on)),
        )
        .await
        .map_err(|e| format!("{e:?}"));
    refused(&lapsing, "only by someone else", "an administrator giving their own profile a temporary suspension");
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    assert_eq!(
        status_type(&status_record(&conductors[0], alice, &hers).await),
        "suspended indefinitely",
        "she is still suspended"
    );
    let accepted: bool = conductors[1]
        .call(
            &bob.zome("administration"),
            "check_if_entity_is_accepted",
            serde_json::json!({ "entity": ENTITY_USERS, "entity_original_action_hash": hers }),
        )
        .await;
    assert!(!accepted, "and she is not accepted");
}

/// In the app, an administrator who is not the network's first cannot give their own
/// profile a temporary suspension, which would lapse into accepted: the call is refused
/// before anything is revoked or written, and their status stays accepted.
///
/// **To make it go red:** drop the own-profile check from `write_status`
/// (`administration/src/status.rs`): validation refuses the write instead, with its
/// own text.
#[tokio::test(flavor = "multi_thread")]
async fn an_administrator_cannot_suspend_their_own_profile_for_a_while() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let his = users[1].clone();
    let everyone = [alice, bob, &mallory];
    invite_administrator((&conductors[0], alice), &his, (&conductors[1], bob), &everyone).await;
    let current = status_record(&conductors[1], bob, &his).await;
    let root = status_link(&conductors[1], bob, &his).await.target.into_action_hash().expect("a status record");
    let a_day_on = Timestamp::now().as_micros() + 86_400_000_000;
    let outcome = conductors[1]
        .call_fallible::<_, Record>(
            &bob.zome("administration"),
            "update_entity_status",
            serde_json::json!({
                "entity": ENTITY_USERS,
                "entity_original_action_hash": his,
                "status_original_action_hash": root,
                "status_previous_action_hash": current.action_address(),
                "new_status": Status {
                    status_type: "suspended temporarily".into(),
                    reason: Some("A break".into()),
                    suspended_until: Some(a_day_on),
                    grant: None,
                    entity: None,
                },
            }),
        )
        .await
        .map(|record| record.action_address().clone())
        .map_err(|e| format!("{e:?}"));
    refused(
        &outcome,
        "Only another administrator or steward can accept your profile",
        "an administrator suspending their own profile for a while",
    );
    assert_eq!(status_type(&status_record(&conductors[0], alice, &his).await), "accepted");
}

/// A catalogue item (a service type, a medium of exchange) changes only by a revision
/// that counts. Mallory, a member, suggests a service type and a medium of her own and
/// links each as the latest revision of an approved one: refused, an update link points
/// only at a revision of the item it starts at. Made an administrator and then removed,
/// she writes a revision of the approved service type on her revoked grant and links it:
/// both valid (validation cannot see a revocation), and readers still show the approved
/// one, as her revision's author did not count when she wrote it (ruling 61).
///
/// Mallory with a modified client.
///
/// **To make it go red:**
/// - drop `check_update_link` from `ServiceTypeUpdates` (or `MediumOfExchangeUpdates`)
///   in its zome's `links.rs`: her own item is linked as the approved one's revision;
/// - let `latest_counted_revision` (`utils/src/grants.rs`) take the newest revision
///   without asking whether its author counted: her revision is read as the latest.
#[tokio::test(flavor = "multi_thread")]
async fn a_catalogue_item_changes_only_by_a_revision_that_counts() {
    const SERVICE_TYPE_UPDATES: u8 = 0;
    const MEDIUM_UPDATES: u8 = 0;
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let hers = users[2].clone();
    let everyone = [alice, bob, &mallory];
    let approved = a_service_type(&conductors[0], alice, "Plumbing").await;
    let medium = a_medium(&conductors[0], alice, "HOURS", "Hours").await;
    await_consistency_s(15, everyone).await.unwrap();
    let service_types = zome_index(&conductors[2], &mallory, "service_types_integrity").await;
    let mediums = zome_index(&conductors[2], &mallory, "mediums_of_exchange_integrity").await;

    // Her own items, linked as revisions of approved ones: refused.
    let suggestion: Record = conductors[2]
        .call(&mallory.zome("service_types"), "suggest_service_type", sample_service_type("Mallory's"))
        .await;
    let borrowed = forge_link(
        &conductors[2],
        &mallory,
        approved.clone().into(),
        suggestion.action_address().clone().into(),
        service_types,
        SERVICE_TYPE_UPDATES,
        vec![],
    )
    .await;
    refused(&borrowed, "ServiceTypeUpdates link points at an update of a service type", "her own service type linked as an approved one's revision");
    let suggested: Record = conductors[2]
        .call(&mallory.zome("mediums_of_exchange"), "suggest_medium_of_exchange", sample_medium_of_exchange("MINE", "Mallory's"))
        .await;
    let borrowed = forge_link(
        &conductors[2],
        &mallory,
        medium.into(),
        suggested.action_address().clone().into(),
        mediums,
        MEDIUM_UPDATES,
        vec![],
    )
    .await;
    refused(&borrowed, "MediumOfExchangeUpdates link points at an update of a medium of exchange", "her own medium linked as an approved one's revision");

    // An administrator, then removed: her revision on the revoked grant is written, and
    // not read.
    invite_administrator((&conductors[0], alice), &hers, (&conductors[2], &mallory), &everyone).await;
    let grants: Vec<Record> = conductors[2]
        .call(&mallory.zome("administration"), "get_agent_grants", mallory.agent_pubkey().clone())
        .await;
    let her_admin = grants
        .into_iter()
        .find(|r| r.entry().to_app_option::<RoleGrant>().unwrap().is_some_and(|g| g.role == "admin"))
        .expect("Mallory holds an admin grant")
        .action_address()
        .clone();
    let _: bool = conductors[0]
        .call(
            &alice.zome("administration"),
            "remove_administrator",
            EntityActionHashAgents {
                entity: ENTITY_NETWORK.to_string(),
                entity_original_action_hash: hers.clone(),
                agent_pubkeys: vec![mallory.agent_pubkey().clone()],
            },
        )
        .await;
    await_consistency_s(15, everyone).await.unwrap();
    let hijack = conductors[2]
        .call_fallible::<_, ActionHash>(
            &mallory.zome("forge"),
            "forge_update",
            serde_json::json!({
                "original_action_hash": approved,
                "entry": SerializedBytes::try_from(ServiceType {
                    name: "Hijacked".into(),
                    description: "rewritten after removal".into(),
                    technical: false,
                    grant: Some(her_admin),
                })
                .unwrap(),
            }),
        )
        .await
        .map_err(|e| format!("{e:?}"))
        .expect("validation cannot see the revocation: her revision is written");
    forge_link(&conductors[2], &mallory, approved.clone().into(), hijack.into(), service_types, SERVICE_TYPE_UPDATES, vec![])
        .await
        .expect("and linked by its author, as a revision of this service type");
    await_consistency_s(15, everyone).await.unwrap();
    let latest: Option<Record> = conductors[1]
        .call(&bob.zome("service_types"), "get_latest_service_type_record", approved)
        .await;
    let latest: ServiceType = latest.expect("the service type reads").entry().to_app_option().unwrap().expect("an entry");
    assert_eq!(latest.name, "Plumbing", "a revision written on a revoked grant is not read");
}

/// An organisation's index links stay, and readers leave out what has ended.
///
/// Alice's organisation is accepted, and Bob and Mallory join it. Mallory, with a
/// modified client, tries to tombstone Bob's `UserOrganizations` pointer, the
/// organisation's `AllOrganizations` entry and its `OrganizationStatus` link: each is
/// refused, as nothing tombstones them (#234). Then, through the app, Bob leaves and
/// Alice removes Mallory: their pointers stay, and neither lists the organisation any
/// more; Alice still does. Bob then proposes an organisation of his own: he lists it
/// while it is pending, and once he withdraws it, neither his list nor the
/// administrators' list of all organisations shows it, though its index link stays.
///
/// Mallory with a modified client; the leaving, removal and withdrawal through the app.
///
/// **To make it go red:**
/// - give `UserOrganizations`, `AllOrganizations` or `OrganizationStatus` back
///   `Tombstone::Open` in `users_organizations_integrity`'s `links.rs`: that tombstone
///   is written;
/// - have `get_user_organizations_links` keep every pointer as a membership: Bob still
///   lists the organisation he left;
/// - drop `is_withdrawn` from `get_user_organizations_links`: Bob still lists his
///   withdrawn proposal;
/// - drop the `is_withdrawn` check from `get_all_organizations_links`: the
///   administrators still list it.
#[tokio::test(flavor = "multi_thread")]
async fn an_organisations_links_stay_and_readers_leave_out_what_ended() {
    const USER_ORGANIZATIONS: u8 = 5;
    const ALL_ORGANIZATIONS: u8 = 7;
    const ORGANIZATION_STATUS: u8 = 10;
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let everyone = [alice, bob, &mallory];
    let users = everyone_accepted(&conductors, &everyone).await;
    let uo = zome_index(&conductors[2], &mallory, "users_organizations_integrity").await;

    let org: Record = conductors[0]
        .call(&alice.zome("users_organizations"), "create_organization", sample_organization("Pointers Org"))
        .await;
    let org = org.signed_action.hashed.hash.clone();
    await_consistency_s(15, everyone).await.unwrap();
    accept_entity(&conductors[0], alice, ENTITY_ORGANIZATIONS, org.clone()).await;
    await_consistency_s(15, everyone).await.unwrap();
    for (i, cell, user) in [(1usize, bob, &users[1]), (2, &mallory, &users[2])] {
        invite_and_accept(
            (&conductors[0], alice),
            "users_organizations",
            "invite_member_to_organization",
            serde_json::json!({ "organization_original_action_hash": org, "user_original_action_hash": user }),
            (&conductors[i], cell),
            &everyone,
        )
        .await;
    }
    await_consistency_s(15, everyone).await.unwrap();

    // Past the app: none of the three can be tombstoned.
    let bobs_pointers = links_of(&conductors[2], &mallory, users[1].clone().into(), uo, USER_ORGANIZATIONS).await;
    let bobs_pointer = bobs_pointers.iter().find(|l| l.target == org.clone().into()).expect("Bob's pointer to the organisation").clone();
    let gone = forge_delete_link(&conductors[2], &mallory, bobs_pointer.create_link_hash.clone()).await;
    refused(&gone, "UserOrganizations: this link is never tombstoned", "Bob's pointer tombstoned");
    let organizations_path = path_hash(&conductors[2], &mallory, "organizations").await;
    let listed = links_of(&conductors[2], &mallory, organizations_path.clone().into(), uo, ALL_ORGANIZATIONS).await;
    let entry = listed.iter().find(|l| l.target == org.clone().into()).expect("the organisation is indexed");
    let gone = forge_delete_link(&conductors[2], &mallory, entry.create_link_hash.clone()).await;
    refused(&gone, "AllOrganizations: this link is never tombstoned", "the organisation's index entry tombstoned");
    let status = links_of(&conductors[2], &mallory, org.clone().into(), uo, ORGANIZATION_STATUS).await;
    let status = status.first().expect("the organisation's status link");
    let gone = forge_delete_link(&conductors[2], &mallory, status.create_link_hash.clone()).await;
    refused(&gone, "OrganizationStatus: this link is never tombstoned", "the organisation's status link tombstoned");

    // Through the app: Bob leaves, Alice removes Mallory.
    let _: bool = conductors[1].call(&bob.zome("users_organizations"), "leave_organization", org.clone()).await;
    let _: bool = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "remove_organization_member",
            serde_json::json!({ "organization_original_action_hash": org, "user_original_action_hash": users[2] }),
        )
        .await;
    await_consistency_s(15, everyone).await.unwrap();
    let lists = |user: ActionHash| {
        let conductor = &conductors[0];
        async move {
            let links: Vec<Link> = conductor
                .call(&alice.zome("users_organizations"), "get_user_organizations_links", user)
                .await;
            links.into_iter().filter_map(|l| l.target.into_action_hash()).collect::<Vec<_>>()
        }
    };
    assert!(!lists(users[1].clone()).await.contains(&org), "Bob, who left, no longer lists the organisation");
    assert!(!lists(users[2].clone()).await.contains(&org), "nor does Mallory, who was removed");
    assert!(lists(users[0].clone()).await.contains(&org), "Alice still does");
    let kept = links_of(&conductors[2], &mallory, users[1].clone().into(), uo, USER_ORGANIZATIONS).await;
    assert!(
        kept.iter().any(|l| l.create_link_hash == bobs_pointer.create_link_hash),
        "Bob's pointer stays"
    );

    // Bob's own proposal, listed while pending, gone from every list once withdrawn.
    let proposal: Record = conductors[1]
        .call(&bob.zome("users_organizations"), "create_organization", sample_organization("Bob's Proposal"))
        .await;
    let proposal = proposal.signed_action.hashed.hash.clone();
    await_consistency_s(15, everyone).await.unwrap();
    assert!(lists(users[1].clone()).await.contains(&proposal), "Bob lists his pending proposal");
    let _: ActionHash = conductors[1]
        .call(&bob.zome("users_organizations"), "delete_organization", proposal.clone())
        .await;
    await_consistency_s(15, everyone).await.unwrap();
    assert!(!lists(users[1].clone()).await.contains(&proposal), "withdrawn, Bob no longer lists it");
    let all: Vec<Link> = conductors[0]
        .call(&alice.zome("users_organizations"), "get_all_organizations_links", ())
        .await;
    assert!(
        !all.iter().any(|l| l.target == proposal.clone().into()),
        "nor do the administrators"
    );
    assert!(all.iter().any(|l| l.target == org.clone().into()), "who still list Alice's organisation");
    let indexed = links_of(&conductors[2], &mallory, organizations_path.into(), uo, ALL_ORGANIZATIONS).await;
    assert!(
        indexed.iter().any(|l| l.target == proposal.clone().into()),
        "the withdrawn proposal's index link stays"
    );
}

/// A listing's links to its service type and mediums of exchange are never tombstoned.
///
/// Alice posts a request and an offer, each naming a service type and a medium. The
/// entry names both, and neither changes on edit (#257), so the eight link types
/// between the catalogue and the listings are an index nobody tombstones (#234), not
/// even an administrator editing someone else's listing. Mallory, with a modified
/// client, tries to tombstone each of the eight: all refused, and the request is still
/// found by its service type and its medium.
///
/// Mallory with a modified client.
///
/// **To make it go red:** give any of the eight specs back `Tombstone::Open` in
/// `service_types_integrity` or `mediums_of_exchange_integrity` `links.rs`: that
/// tombstone is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_listings_catalogue_links_are_never_tombstoned() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let gardening = a_service_type(&conductors[0], alice, "Gardening").await;
    let fpf = a_medium(&conductors[0], alice, "PIF", "Free/Pay it Forward").await;
    let request: Record = conductors[0]
        .call(&alice.zome("requests"), "create_request", sample_request("Alice's request", gardening.clone(), fpf.clone()))
        .await;
    let request = request.action_address().clone();
    let offer: Record = conductors[0]
        .call(&alice.zome("offers"), "create_offer", sample_offer("Alice's offer", gardening.clone(), fpf.clone()))
        .await;
    let offer = offer.action_address().clone();
    await_consistency_s(30, [alice, &mallory]).await.unwrap();
    let st = zome_index(&conductors[1], &mallory, "service_types_integrity").await;
    let me = zome_index(&conductors[1], &mallory, "mediums_of_exchange_integrity").await;

    for (zome, base, link_type, name) in [
        (st, AnyLinkableHash::from(gardening.clone()), 2u8, "ServiceTypeToRequest"),
        (st, AnyLinkableHash::from(request.clone()), 3, "RequestToServiceType"),
        (st, AnyLinkableHash::from(gardening.clone()), 4, "ServiceTypeToOffer"),
        (st, AnyLinkableHash::from(offer.clone()), 5, "OfferToServiceType"),
        (me, AnyLinkableHash::from(fpf.clone()), 2, "MediumOfExchangeToRequest"),
        (me, AnyLinkableHash::from(request.clone()), 3, "RequestToMediumOfExchange"),
        (me, AnyLinkableHash::from(fpf.clone()), 4, "MediumOfExchangeToOffer"),
        (me, AnyLinkableHash::from(offer.clone()), 5, "OfferToMediumOfExchange"),
    ] {
        let links = links_of(&conductors[1], &mallory, base, zome, link_type).await;
        let link = links.first().unwrap_or_else(|| panic!("Alice's listing has a {name} link"));
        let gone = forge_delete_link(&conductors[1], &mallory, link.create_link_hash.clone()).await;
        refused(&gone, &format!("{name}: this link is never tombstoned"), &format!("a {name} link tombstoned"));
    }

    let by_type: Vec<Record> = conductors[1]
        .call(&mallory.zome("service_types"), "get_requests_for_service_type", gardening)
        .await;
    assert!(by_type.iter().any(|r| r.action_address() == &request), "the request is still found by its service type");
    let by_medium: Vec<Record> = conductors[1]
        .call(&mallory.zome("mediums_of_exchange"), "get_requests_for_medium_of_exchange", fpf)
        .await;
    assert!(by_medium.iter().any(|r| r.action_address() == &request), "and by its medium");
}

/// An active listing is linked from the bucket of the week it was created in, and the
/// index of weeks lists that bucket with its week in the tag (#626).
///
/// Mallory, an accepted member, posts a request and an offer through the app: each is
/// linked from its week's bucket, the bucket is on the index, and the active reads find
/// them. Then, with a modified client, she tries to move her request into another week,
/// or back onto the old single anchor, and to write week links that don't fit the rule:
/// a week ahead of when the link is written, a target that isn't the tag's bucket, a tag
/// that isn't a week, a base that isn't the index. All refused, as is a tombstone of a
/// week link. A week link for the week before is accepted: a listing created at the turn
/// of a week links a moment later.
///
/// Mallory posts through the app; the rest is Mallory with a modified client.
///
/// **To make it go red:**
/// - drop the `ActiveRequests` arm that calls `weeks::check_in_its_week` in
///   `requests_integrity`'s `links.rs`: her link from another week is written (the same
///   for `ActiveOffers` in `offers_integrity`);
/// - drop the week-of-its-time check in `weeks::check_week_link`: the week ahead is written;
/// - drop its target check: the link to another week's bucket is written;
/// - give `RequestWeeks` `Tombstone::Open`: the tombstone is written.
#[tokio::test(flavor = "multi_thread")]
async fn an_active_listing_sits_in_its_weeks_bucket() {
    const ACTIVE: u8 = 2; // LinkTypes::ActiveRequests and ::ActiveOffers
    const WEEKS: u8 = 8; // LinkTypes::RequestWeeks and ::OfferWeeks
    const WEEK_MICROS: i64 = 604_800_000_000;
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let gardening = a_service_type(&conductors[0], alice, "Gardening").await;
    let fpf = a_medium(&conductors[0], alice, "PIF", "Free/Pay it Forward").await;
    // Mallory's node must see both approved before she posts.
    await_consistency_s(30, [alice, &mallory]).await.unwrap();
    let request: Record = conductors[1]
        .call(&mallory.zome("requests"), "create_request", sample_request("Mallory's request", gardening.clone(), fpf.clone()))
        .await;
    let offer: Record = conductors[1]
        .call(&mallory.zome("offers"), "create_offer", sample_offer("Mallory's offer", gardening, fpf))
        .await;
    await_consistency_s(30, [alice, &mallory]).await.unwrap();
    let week = request.action().timestamp().as_micros().div_euclid(WEEK_MICROS);
    let request = request.action_address().clone();
    let offer_week = offer.action().timestamp().as_micros().div_euclid(WEEK_MICROS);
    let offer = offer.action_address().clone();
    let rq = zome_index(&conductors[1], &mallory, "requests_integrity").await;
    let of = zome_index(&conductors[1], &mallory, "offers_integrity").await;
    let bucket = |list: &'static str, n: i64| {
        let (conductor, cell) = (&conductors[1], &mallory);
        async move { AnyLinkableHash::from(path_hash(conductor, cell, &format!("{list}.active.w{n}")).await) }
    };
    let index = AnyLinkableHash::from(path_hash(&conductors[1], &mallory, "requests.active.weeks").await);

    // Through the app: in its week's bucket, the bucket on the index, and read.
    let in_bucket = links_of(&conductors[1], &mallory, bucket("requests", week).await, rq, ACTIVE).await;
    assert!(in_bucket.iter().any(|l| l.target == request.clone().into()), "the request is in its week's bucket");
    let in_bucket = links_of(&conductors[1], &mallory, bucket("offers", offer_week).await, of, ACTIVE).await;
    assert!(in_bucket.iter().any(|l| l.target == offer.clone().into()), "and the offer in its");
    let listed_weeks = links_of(&conductors[1], &mallory, index.clone(), rq, WEEKS).await;
    let week_link = listed_weeks
        .iter()
        .find(|l| l.tag.0 == week.to_le_bytes().to_vec())
        .expect("the index lists the week")
        .clone();
    assert_eq!(week_link.target, bucket("requests", week).await, "its link points at the week's bucket");
    let active: Vec<Record> = conductors[0].call(&alice.zome("requests"), "get_active_requests", ()).await;
    assert!(active.iter().any(|r| r.action_address() == &request), "the active read finds the request");
    let active: Vec<Record> = conductors[0].call(&alice.zome("offers"), "get_active_offers", ()).await;
    assert!(active.iter().any(|r| r.action_address() == &offer), "and the offer");

    // Past the app: another week's bucket, or the old anchor.
    let refusal = format!("an active listing is linked from the bucket of the week it was created in, week {week}");
    let moved = forge_link(&conductors[1], &mallory, bucket("requests", week + 1).await, request.clone().into(), rq, ACTIVE, vec![]).await;
    refused(&moved, &refusal, "her request linked from next week's bucket");
    let old = AnyLinkableHash::from(path_hash(&conductors[1], &mallory, "requests.active").await);
    let moved = forge_link(&conductors[1], &mallory, old, request.clone().into(), rq, ACTIVE, vec![]).await;
    refused(&moved, &refusal, "her request linked from the old single anchor");
    let moved = forge_link(&conductors[1], &mallory, bucket("offers", offer_week + 1).await, offer.clone().into(), of, ACTIVE, vec![]).await;
    refused(
        &moved,
        &format!("an active listing is linked from the bucket of the week it was created in, week {offer_week}"),
        "her offer linked from next week's bucket",
    );

    // Week links that don't fit.
    let ahead = forge_link(&conductors[1], &mallory, index.clone(), bucket("requests", week + 2).await, rq, WEEKS, (week + 2).to_le_bytes().to_vec()).await;
    refused(&ahead, &format!("not week {}", week + 2), "a week link for a week ahead");
    let offers_index = AnyLinkableHash::from(path_hash(&conductors[1], &mallory, "offers.active.weeks").await);
    let ahead = forge_link(&conductors[1], &mallory, offers_index, bucket("offers", week + 2).await, of, WEEKS, (week + 2).to_le_bytes().to_vec()).await;
    refused(&ahead, &format!("not week {}", week + 2), "an offers week link for a week ahead");
    let elsewhere = forge_link(&conductors[1], &mallory, index.clone(), bucket("requests", week - 1).await, rq, WEEKS, week.to_le_bytes().to_vec()).await;
    refused(&elsewhere, &format!("must be week {week}'s bucket"), "a week link to another week's bucket");
    let not_a_week = forge_link(&conductors[1], &mallory, index.clone(), bucket("requests", week).await, rq, WEEKS, vec![1, 2, 3]).await;
    refused(&not_a_week, "a week link's tag must name a week", "a week link whose tag is not a week");
    let wrong_base = forge_link(&conductors[1], &mallory, bucket("requests", week).await, bucket("requests", week).await, rq, WEEKS, week.to_le_bytes().to_vec()).await;
    refused(&wrong_base, "requests.active.weeks", "a week link from somewhere other than the index");
    // The week before the one this link is written in, read from the clock now, not from
    // the request, in case a week turned since it was posted.
    let this_week = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_micros() as i64)
        .div_euclid(WEEK_MICROS);
    forge_link(&conductors[1], &mallory, index.clone(), bucket("requests", this_week - 1).await, rq, WEEKS, (this_week - 1).to_le_bytes().to_vec())
        .await
        .expect("a week link for the week before is accepted");
    let gone = forge_delete_link(&conductors[1], &mallory, week_link.create_link_hash.clone()).await;
    refused(&gone, "RequestWeeks: this link is never tombstoned", "a week link tombstoned");
}
