//! The chain of grants, at the validation level.
//!
//! Mallory runs a modified client: her conductor carries the `forge` zome,
//! which writes entries and links by type index past every coordinator rule.
//! The integrity zomes are the same, so she is on the same network as Alice
//! and Bob. A write her own conductor refuses never reaches them; a write it
//! accepts does. Each case runs alone, one per process.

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

/// Everyone creates a profile; Alice, the first real agent, is the
/// administrator (the progenitor, or, in development mode, the first user who
/// claims the seat, #600) and accepts everyone. Returns each agent's user hash
/// in conductor order.
async fn everyone_accepted(conductors: &SweetConductorBatch, cells: &[&SweetCell]) -> Vec<ActionHash> {
    for (i, cell) in cells.iter().enumerate() {
        conductors[i]
            .call::<_, Record>(
                &cell.zome("users_organizations"),
                "create_user",
                sample_user(format!("Agent {i}")),
            )
            .await;
        if i == 0 {
            claim_first_administrator_if_open(&conductors[0], cell).await;
        }
    }
    await_consistency_s(15, cells.iter().copied()).await.unwrap();
    let mut users = Vec::new();
    for (i, cell) in cells.iter().enumerate() {
        users.push(user_of(&conductors[i], cell).await);
    }
    for user in &users {
        accept_entity(&conductors[0], cells[0], ENTITY_USERS, user.clone()).await;
    }
    await_consistency_s(15, cells.iter().copied()).await.unwrap();
    users
}

/// The index of an integrity zome, read from the DNA, so the forged write
/// lands in the zome it is aimed at.
async fn zome_index(conductor: &SweetConductor, mallory: &SweetCell, name: &str) -> u8 {
    let names: Vec<String> = conductor
        .call(&mallory.zome("forge"), "integrity_zome_names", ())
        .await;
    names
        .iter()
        .position(|n| n == name)
        .unwrap_or_else(|| panic!("{name} is not an integrity zome; got {names:?}")) as u8
}

/// An agent's live grants, by hash, with their entries.
async fn grants_of(
    conductor: &SweetConductor,
    cell: &SweetCell,
    agent: &AgentPubKey,
) -> Vec<(ActionHash, RoleGrant)> {
    let records: Vec<Record> = conductor
        .call(&cell.zome("administration"), "get_agent_grants", agent.clone())
        .await;
    records
        .into_iter()
        .map(|r| {
            let grant: RoleGrant = r.entry().to_app_option().unwrap().expect("a grant entry");
            (r.action_address().clone(), grant)
        })
        .collect()
}

async fn grant_for_role(
    conductor: &SweetConductor,
    cell: &SweetCell,
    agent: &AgentPubKey,
    role: &str,
) -> ActionHash {
    grants_of(conductor, cell, agent)
        .await
        .into_iter()
        .find(|(_, g)| g.role == role)
        .unwrap_or_else(|| panic!("{agent:?} should hold a {role} grant"))
        .0
}

fn a_request(title: &str, grant: Option<ActionHash>) -> Request {
    Request {
        title: title.to_string(),
        description: "forged past the coordinator".to_string(),
        contact_preference: "Email".to_string(),
        timeframe: None,
        time_estimate_hours: None,
        amount: None,
        time_preference: "Morning".to_string(),
        time_zone: None,
        interaction_type: "Virtual".to_string(),
        links: vec![],
        status: "Active".to_string(),
        grant,
    }
}

fn an_offer(title: &str, grant: Option<ActionHash>) -> Offer {
    Offer {
        title: title.to_string(),
        description: "forged past the coordinator".to_string(),
        time_preference: "Morning".to_string(),
        time_zone: None,
        interaction_type: "Virtual".to_string(),
        links: vec![],
        timeframe: None,
        time_estimate_hours: None,
        amount: None,
        status: "Active".to_string(),
        grant,
    }
}

/// Mirror of `EncryptedMessage` from `messaging_integrity`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct EncryptedMessage {
    encrypted: XSalsa20Poly1305EncryptedData,
    #[serde(default)]
    grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(EncryptedMessage);

/// Mirror of the messaging coordinator's `SendMessageInput`.
#[derive(Debug, Clone)]
struct SendMessageInput {
    to_user: ActionHash,
    content: String,
}

impl serde::Serialize for SendMessageInput {
    /// With a fresh send id: the coordinator refuses a send without one, and no case here
    /// is about it.
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut out = serializer.serialize_struct("SendMessageInput", 3)?;
        out.serialize_field("toUser", &self.to_user)?;
        out.serialize_field("content", &self.content)?;
        out.serialize_field("sendId", &fresh_send_id())?;
        out.end()
    }
}

/// Mirror of the messaging coordinator's `SentMessage`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SentMessage {
    agent: AgentPubKey,
    hash: ActionHash,
}

/// Mirror of `Interest` from `exchanges_integrity`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Interest {
    listing: ActionHash,
    listing_type: String,
    user: ActionHash,
    grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(Interest);

/// Mirror of `MediumOfExchange` from `mediums_of_exchange_integrity`, with the
/// grant field a forged update has to carry.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct MediumWithGrant {
    code: String,
    name: String,
    description: Option<String>,
    exchange_type: String,
    resource_spec_hrea_id: Option<String>,
    grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(MediumWithGrant);

/// An organisation and one of its people, as the membership calls take them.
fn pair(organization: &ActionHash, user: &ActionHash) -> serde_json::Value {
    serde_json::json!({
        "organization_original_action_hash": organization,
        "user_original_action_hash": user,
    })
}

/// Whether the coordinator link names this user, as the interface asks it.
async fn is_coordinator(
    conductor: &SweetConductor,
    cell: &SweetCell,
    organization: &ActionHash,
    user: &ActionHash,
) -> bool {
    conductor
        .call(
            &cell.zome("users_organizations"),
            "is_organization_coordinator",
            pair(organization, user),
        )
        .await
}

/// The grant that lets `agent` do something to an organisation, or none.
async fn grant_over(
    conductor: &SweetConductor,
    cell: &SweetCell,
    agent: &AgentPubKey,
    ability: &str,
    organization: &ActionHash,
) -> Option<ActionHash> {
    conductor
        .call(
            &cell.zome("administration"),
            "can",
            serde_json::json!({ "agent": agent, "ability": ability, "scope": organization }),
        )
        .await
}

/// An administrator moves an organisation to a status, from whatever it holds now.
async fn set_organization_status(
    conductor: &SweetConductor,
    admin: &SweetCell,
    organization: &ActionHash,
    status_type: &str,
    reason: Option<&str>,
) {
    let latest: Option<Record> = conductor
        .call(
            &admin.zome("administration"),
            "get_latest_status_record_for_entity",
            serde_json::json!({
                "entity": ENTITY_ORGANIZATIONS,
                "entity_original_action_hash": organization,
            }),
        )
        .await;
    let latest = latest.expect("the organisation has a status").action_address().clone();
    let _: Record = conductor
        .call(
            &admin.zome("administration"),
            "update_entity_status",
            serde_json::json!({
                "entity": ENTITY_ORGANIZATIONS,
                "entity_original_action_hash": organization,
                "status_original_action_hash": latest,
                "status_previous_action_hash": latest,
                "new_status": {
                    "status_type": status_type,
                    "reason": reason,
                    "suspended_until": null
                }
            }),
        )
        .await;
}

/// `delete_organization` through the app, with the refusal as text.
async fn delete_organization(
    conductor: &SweetConductor,
    cell: &SweetCell,
    organization: &ActionHash,
) -> Result<ActionHash, String> {
    reason(
        conductor
            .call_fallible(
                &cell.zome("users_organizations"),
                "delete_organization",
                organization.clone(),
            )
            .await,
    )
}

fn reason<T, E: std::fmt::Debug>(outcome: Result<T, E>) -> Result<T, String> {
    outcome.map_err(|e| format!("{e:?}"))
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

async fn forge_update<E: TryInto<SerializedBytes>>(
    conductor: &SweetConductor,
    mallory: &SweetCell,
    original: &ActionHash,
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
                "forge_update",
                serde_json::json!({
                    "original_action_hash": original,
                    "entry": bytes,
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

/// Mallory's latest status record.
async fn status_of(conductor: &SweetConductor, cell: &SweetCell, user: &ActionHash) -> Record {
    let status: Option<Record> = conductor
        .call(
            &cell.zome("administration"),
            "get_latest_status_record_for_entity",
            serde_json::json!({ "entity": ENTITY_USERS, "entity_original_action_hash": user }),
        )
        .await;
    status.expect("the user has a status")
}

/// A link of any type, with any tag, written past the coordinator.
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
            .call_fallible(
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

/// The app's one permission question, as any honest node asks it: the grant
/// that lets `agent` administer the network, or none.
async fn admin_grant_of(
    conductor: &SweetConductor,
    cell: &SweetCell,
    agent: &AgentPubKey,
) -> Option<ActionHash> {
    conductor
        .call(
            &cell.zome("administration"),
            "can",
            serde_json::json!({ "agent": agent, "ability": "Administer", "scope": null }),
        )
        .await
}

/// A `Status` with one field too many. It decodes as a `Status` (serde ignores
/// the extra key) and, read by anything that does not check the entry type, as
/// a `RoleRevocation { grant, authority, reason }` as well.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct StatusShapedLikeARevocation {
    status_type: String,
    reason: Option<String>,
    suspended_until: Option<i64>,
    grant: Option<ActionHash>,
    authority: ActionHash,
}
holochain_serialized_bytes::holochain_serial!(StatusShapedLikeARevocation);

/// An organisation's latest record, as an honest app reads it.
async fn latest_organization(conductor: &SweetConductor, cell: &SweetCell, organization: &ActionHash) -> Record {
    conductor
        .call::<_, Option<Record>>(
            &cell.zome("users_organizations"),
            "get_latest_organization_record",
            organization.clone(),
        )
        .await
        .expect("the organisation is readable")
}

/// The organisation as its latest record holds it, for a forged edit to start from.
fn organization_as_claimed(record: &Record) -> Organization {
    record
        .entry()
        .to_app_option::<Organization>()
        .ok()
        .flatten()
        .expect("the record holds an organisation")
}

/// An honest edit of an organisation by `cell`, renaming it.
async fn edit_as(
    conductor: &SweetConductor,
    cell: &SweetCell,
    organization: &ActionHash,
    name: &str,
) -> Result<Record, String> {
    let latest = latest_organization(conductor, cell, organization).await;
    reason(
        conductor
            .call_fallible(
                &cell.zome("users_organizations"),
                "update_organization",
                serde_json::json!({
                    "original_action_hash": organization,
                    "previous_action_hash": latest.action_address(),
                    "updated_organization": sample_organization(name),
                }),
            )
            .await,
    )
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

// ── Entry indexes, from the integrity zomes' enums ──────────────────────────

/// `Status`, the first entry type of `administration_integrity`.
const STATUS: u8 = 0;
const REQUEST: u8 = 0;
const OFFER: u8 = 0;
const ENCRYPTED_MESSAGE: u8 = 0;
/// `Inbox` in `messaging_integrity::LinkTypes`.
const INBOX_LINK: u8 = 0;
/// `Interest`, the first entry type of `exchanges_integrity`.
const INTEREST: u8 = 0;
/// `UserUpdates` and `OrganizationUpdates` in `users_organizations_integrity::LinkTypes`.
const USER_UPDATES_LINK: u8 = 0;
const ORGANIZATION_UPDATES_LINK: u8 = 6;
/// `OrganizationMembers`, after `OrganizationCoordinators`.
const ORGANIZATION_MEMBERS_LINK: u8 = 9;
const SERVICE_TYPE: u8 = 0;
/// After `Status`: `utils::grants::ROLE_GRANT_ENTRY_INDEX`.
const ROLE_GRANT: u8 = 1;
/// `OrganizationCoordinators` in `users_organizations_integrity::LinkTypes`.
const ORGANIZATION_COORDINATORS_LINK: u8 = 8;
/// `AgentAdministrators` in `administration_integrity::LinkTypes`.
const AGENT_ADMINISTRATORS_LINK: u8 = 1;
/// `AllGrants`, between `AgentGrants` and `GrantRevocations`.
const ALL_GRANTS_LINK: u8 = 7;
/// After `RoleGrant`: `RoleRevocation` in `administration_integrity::EntryTypes`.
const ROLE_REVOCATION: u8 = 2;
/// `AgentGrants` and `GrantRevocations` in `administration_integrity::LinkTypes`.
const AGENT_GRANTS_LINK: u8 = 6;
const GRANT_REVOCATIONS_LINK: u8 = 8;
/// `AcceptedEntity` in `administration_integrity::LinkTypes`.
const ACCEPTED_ENTITY_LINK: u8 = 5;

// ── Cases ───────────────────────────────────────────────────────────────────

/// A listing carries the member grant its author holds, and nothing else does.
///
/// Four forgeries and one honest write, all past the coordinator: no grant;
/// someone else's grant; a grant of the wrong role; a grant whose authority
/// could not give it. Then Mallory's own member grant, which Alice reads.
///
/// **To make this go red:** make `utils::grants::check_act` return `Ok(Ok(..))`
/// before it looks at anything. Every forgery is then written.
#[tokio::test(flavor = "multi_thread")]
async fn a_listing_carries_the_member_grant_its_author_holds() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let requests = zome_index(&conductors[2], &mallory, "requests_integrity").await;
    let administration = zome_index(&conductors[2], &mallory, "administration_integrity").await;

    // No grant.
    let no_grant = forge_entry(&conductors[2], &mallory, requests, REQUEST, a_request("no grant", None)).await;
    refused(&no_grant, "needs a grant for Participate", "a listing with no grant");

    // Someone else's grant.
    let bobs = grant_for_role(&conductors[1], bob, bob.agent_pubkey(), "member").await;
    let borrowed = forge_entry(&conductors[2], &mallory, requests, REQUEST, a_request("borrowed", Some(bobs))).await;
    refused(&borrowed, "held by someone else", "a listing with Bob's grant");

    // A grant of the wrong role: Alice makes Mallory an administrator.
    conductors[0]
        .call::<_, bool>(
            &alice.zome("administration"),
            "add_administrator",
            serde_json::json!({
                "entity": ENTITY_NETWORK,
                "entity_original_action_hash": users[2],
                "agent_pubkeys": [mallory.agent_pubkey()],
            }),
        )
        .await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let admin = grant_for_role(&conductors[2], &mallory, mallory.agent_pubkey(), "admin").await;
    let wrong_role = forge_entry(&conductors[2], &mallory, requests, REQUEST, a_request("as admin", Some(admin))).await;
    refused(&wrong_role, "does not cover Participate", "a listing with an admin grant");

    // A grant whose authority could not give it: a member grant resting on a
    // member grant. The grant itself is refused, so nothing can rest on it.
    let mine = grant_for_role(&conductors[2], &mallory, mallory.agent_pubkey(), "member").await;
    let self_made = forge_entry(
        &conductors[2],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "member".to_string(),
            holder: mallory.agent_pubkey().clone(),
            scope: None,
            authority: Authority::Grant(mine.clone()),
        },
    )
    .await;
    refused(&self_made, "a member may not grant member", "a grant resting on a member grant");
    let on_bobs = forge_entry(
        &conductors[2],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "member".to_string(),
            holder: mallory.agent_pubkey().clone(),
            scope: None,
            authority: Authority::Grant(
                grant_for_role(&conductors[1], bob, bob.agent_pubkey(), "member").await,
            ),
        },
    )
    .await;
    refused(&on_bobs, "written by the holder of the grant it rests on", "a grant resting on Bob's grant");

    // The honest write: her own member grant.
    let honest = forge_entry(&conductors[2], &mallory, requests, REQUEST, a_request("honest", Some(mine))).await;
    let hash = honest.unwrap_or_else(|e| panic!("a listing with its author's member grant should be written; got {e}"));
    await_consistency_s(30, [alice, bob, &mallory]).await.unwrap();
    let read: Option<Record> = conductors[0]
        .call(&alice.zome("requests"), "get_request", hash)
        .await;
    assert!(read.is_some(), "Alice should read the listing Mallory wrote with her grant");
}

/// A message carries the member grant its author holds, so an agent who was
/// never accepted cannot use the network to carry messages.
///
/// Mallory applies and is not accepted. The coordinator refuses her; past it,
/// she replays the ciphertext of a real message Bob sent, under her own name,
/// with no grant and then with Bob's. Both are refused, so neither is
/// published and no `Inbox` link can point at them. Once Alice accepts her,
/// her own grant carries a forged message and its `Inbox` link, and the
/// coordinator sends for her, filling the grant in itself.
///
/// **To make this go red:** in `messaging_integrity/src/message.rs`, return
/// `Valid` from `validate_encrypted_message` after the size rule. Both
/// forgeries are then written. Leaving the grant out of `deliver` in the
/// coordinator instead fails the last step, and every honest send in the
/// messaging suites.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_carries_the_member_grant_its_author_holds() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob]).await;
    conductors[2]
        .call::<_, Record>(
            &mallory.zome("users_organizations"),
            "create_user",
            sample_user("Mallory"),
        )
        .await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let mallorys_user = user_of(&conductors[2], &mallory).await;
    let messaging = zome_index(&conductors[2], &mallory, "messaging_integrity").await;

    // The coordinator refuses an applicant first, with the clearer error.
    let through_the_app: Result<Vec<SentMessage>, String> = reason(
        conductors[2]
            .call_fallible(
                &mallory.zome("messaging"),
                "send_message",
                SendMessageInput {
                    to_user: users[1].clone(),
                    content: "let me in".to_string(),
                },
            )
            .await,
    );
    match through_the_app {
        Ok(sent) => panic!("an applicant's message should be refused, but was sent as {sent:?}"),
        Err(text) => assert!(
            text.contains("not accepted yet"),
            "an applicant's message should be refused as not accepted; got {text}"
        ),
    }

    // A real ciphertext to replay: Bob writes to Alice through the app.
    let sent: Vec<SentMessage> = conductors[1]
        .call(
            &bob.zome("messaging"),
            "send_message",
            SendMessageInput {
                to_user: users[0].clone(),
                content: "the kettle is on".to_string(),
            },
        )
        .await;
    await_consistency_s(30, [alice, bob, &mallory]).await.unwrap();
    let bobs_record: Option<Record> = conductors[2]
        .call(&mallory.zome("forge"), "forge_get", sent[0].hash.clone())
        .await;
    let bobs_message: EncryptedMessage = bobs_record
        .expect("Mallory should see the message Bob sent")
        .entry()
        .to_app_option()
        .unwrap()
        .expect("an EncryptedMessage entry");
    assert!(bobs_message.grant.is_some(), "Bob's message should carry his member grant");
    let replay = |grant: Option<ActionHash>| EncryptedMessage {
        encrypted: bobs_message.encrypted.clone(),
        grant,
    };

    // No grant.
    let no_grant = forge_entry(&conductors[2], &mallory, messaging, ENCRYPTED_MESSAGE, replay(None)).await;
    refused(&no_grant, "needs a grant for Participate", "an applicant's message with no grant");

    // Bob's grant, copied from his own message.
    let borrowed = forge_entry(&conductors[2], &mallory, messaging, ENCRYPTED_MESSAGE, replay(bobs_message.grant.clone())).await;
    refused(&borrowed, "held by someone else", "an applicant's message with Bob's grant");

    // Accepted, her own grant carries a message and its Inbox link.
    accept_entity(&conductors[0], alice, ENTITY_USERS, mallorys_user).await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let mine = grant_for_role(&conductors[2], &mallory, mallory.agent_pubkey(), "member").await;
    let honest = forge_entry(&conductors[2], &mallory, messaging, ENCRYPTED_MESSAGE, replay(Some(mine))).await;
    let hash = honest.unwrap_or_else(|e| panic!("a member's message with her own grant should be written; got {e}"));
    let link = reason(
        conductors[2]
            .call_fallible::<_, ActionHash>(
                &mallory.zome("forge"),
                "forge_link",
                serde_json::json!({
                    "base": AnyLinkableHash::from(bob.agent_pubkey().clone()),
                    "target": AnyLinkableHash::from(hash),
                    "zome_index": messaging,
                    "link_type": INBOX_LINK,
                    "tag": Vec::<u8>::new(),
                }),
            )
            .await,
    );
    link.unwrap_or_else(|e| panic!("an Inbox link to a member's own message should be written; got {e}"));

    // And the coordinator fills the grant in for her.
    let sent: Vec<SentMessage> = conductors[2]
        .call(
            &mallory.zome("messaging"),
            "send_message",
            SendMessageInput {
                to_user: users[1].clone(),
                content: "thanks for having me".to_string(),
            },
        )
        .await;
    assert!(!sent.is_empty(), "an accepted member's message should be sent through the app");
}

/// A listing is edited by its author, who needs no grant, or by an
/// administrator, whose update carries the admin grant. Anyone else is refused.
///
/// **To make this go red:** make `validate_request_grant` in
/// `requests_integrity/src/request.rs` return `Valid` for an update. Mallory's
/// forged edit is then written.
#[tokio::test(flavor = "multi_thread")]
async fn a_listing_is_edited_by_its_author_or_an_administrator() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let st = a_service_type(&conductors[0], alice, "Gardening").await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    let record: Record = conductors[1]
        .call(&bob.zome("requests"), "create_request", sample_request("Bob's listing", st.clone()))
        .await;
    let original = record.action_address().clone();
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    // Mallory, neither author nor administrator, past the coordinator.
    let forged = forge_update(&conductors[2], &mallory, &original, a_request("Mallory's edit", None)).await;
    refused(&forged, "needs a grant for Administer", "an edit by a member who is not the author");

    let edit = |title: &str| {
        let mut input = sample_request(title, st.clone());
        input.request.title = title.to_string();
        serde_json::json!({
            "original_action_hash": original,
            "previous_action_hash": original,
            "updated_request": input.request,
            "service_type_hash": st,
            "medium_of_exchange_hashes": [],
        })
    };
    // The author.
    let by_bob: Record = conductors[1]
        .call(&bob.zome("requests"), "update_request", edit("Bob's edit"))
        .await;
    // Alice updates Bob's revision, so it has to have reached her first.
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    // An administrator, with her grant.
    let by_alice: Record = conductors[0]
        .call(
            &alice.zome("requests"),
            "update_request",
            serde_json::json!({
                "original_action_hash": original,
                "previous_action_hash": by_bob.action_address(),
                "updated_request": sample_request("Alice's edit", st.clone()).request,
                "service_type_hash": st,
                "medium_of_exchange_hashes": [],
            }),
        )
        .await;
    let written: Request = by_alice.entry().to_app_option().unwrap().expect("a request");
    assert_eq!(written.title, "Alice's edit");
    assert!(written.grant.is_some(), "the administrator's edit carries her grant");
    let bobs: Request = by_bob.entry().to_app_option().unwrap().expect("a request");
    assert!(bobs.grant.is_none(), "the author's edit carries no grant");
}

/// Approval is what makes an organisation's creator its coordinator: before
/// it the creator cannot act as one, after it they can, and `can` finds the
/// grant. A coordinator of another organisation is refused, past the
/// coordinator, on both the record and the membership links. At the end an
/// administrator revokes the creator's grant on its own, leaving the link, and
/// gives it back through the same call that adds a coordinator.
///
/// **To make this go red:** in `users_organizations_integrity`, make
/// `validate_organization_write` return `Valid` for an update (the forged edit
/// is written), or make `validate_create_link_organization_membership` return
/// `Valid` before it reads the tag (the forged links are). In the coordinator,
/// drop `require_coordinate` from `add_member_to_organization`: the pending
/// creator is then refused for the organisation's status, not for the role.
/// Or let `register_approved_coordinator` take a coordinator's grant: Bob's
/// direct call then writes the links.
#[tokio::test(flavor = "multi_thread")]
async fn approval_makes_the_creator_coordinator_and_only_of_that_organisation() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;

    let org: Record = conductors[1]
        .call(&bob.zome("users_organizations"), "create_organization", sample_organization("Bob's"))
        .await;
    let org = org.action_address().clone();
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    let mallory_as_member = serde_json::json!({
        "organization_original_action_hash": org,
        "user_original_action_hash": users[2],
    });
    // Pending: Bob is not a coordinator and cannot add a member.
    let before: bool = conductors[1]
        .call(
            &bob.zome("users_organizations"),
            "is_organization_coordinator",
            serde_json::json!({
                "organization_original_action_hash": org,
                "user_original_action_hash": users[1],
            }),
        )
        .await;
    assert!(!before, "the creator is not a coordinator while the organisation is pending");
    let early = reason(
        conductors[1]
            .call_fallible::<_, bool>(&bob.zome("users_organizations"), "add_member_to_organization", mallory_as_member.clone())
            .await,
    );
    match early {
        Ok(_) => panic!("a pending organisation's creator should not be able to add members"),
        Err(text) => assert!(
            text.contains("Not a coordinator"),
            "a pending organisation's creator should be refused as not a coordinator; got {text}"
        ),
    }

    // Approval.
    accept_entity(&conductors[0], alice, ENTITY_ORGANIZATIONS, org.clone()).await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let after: bool = conductors[1]
        .call(
            &bob.zome("users_organizations"),
            "is_organization_coordinator",
            serde_json::json!({
                "organization_original_action_hash": org,
                "user_original_action_hash": users[1],
            }),
        )
        .await;
    assert!(after, "approval makes the creator coordinator");
    let can: Option<ActionHash> = conductors[1]
        .call(
            &bob.zome("administration"),
            "can",
            serde_json::json!({ "agent": bob.agent_pubkey(), "ability": "Coordinate", "scope": org }),
        )
        .await;
    assert!(can.is_some(), "`can` finds the coordinator grant");

    // The call that writes an approval's links is the approver's. A coordinator
    // adds people through the calls that check the user and write the grant.
    let direct = reason(
        conductors[1]
            .call_fallible::<_, bool>(
                &bob.zome("users_organizations"),
                "register_approved_coordinator",
                serde_json::json!({
                    "organization_original_action_hash": org,
                    "user_original_action_hash": users[2],
                }),
            )
            .await,
    );
    match direct {
        Ok(_) => panic!("a coordinator should not be able to write an approval's links"),
        Err(text) => assert!(
            text.contains("Unauthorized"),
            "a coordinator writing an approval's links should be refused as unauthorized; got {text}"
        ),
    }
    let added: bool = conductors[1]
        .call(&bob.zome("users_organizations"), "add_member_to_organization", mallory_as_member)
        .await;
    assert!(added);

    // Mallory founds her own organisation and is its coordinator.
    let hers: Record = conductors[2]
        .call(&mallory.zome("users_organizations"), "create_organization", sample_organization("Mallory's"))
        .await;
    let hers = hers.action_address().clone();
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    accept_entity(&conductors[0], alice, ENTITY_ORGANIZATIONS, hers.clone()).await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let her_grant = grant_for_role(&conductors[2], &mallory, mallory.agent_pubkey(), "org_coordinator").await;

    // Her grant does not reach Bob's organisation: the record, then the link.
    let mut edit = sample_organization("Bob's, renamed");
    edit.name = "Bob's, renamed".to_string();
    let forged_edit = forge_update(
        &conductors[2],
        &mallory,
        &org,
        Organization {
            name: edit.name,
            description: edit.description,
            full_legal_name: edit.full_legal_name,
            logo: None,
            email: edit.email,
            urls: edit.urls,
            location: edit.location,
            grant: Some(her_grant.clone()),
            founding_keys: None,
            founding_quorum: None,
        },
    )
    .await;
    refused(&forged_edit, "does not cover Coordinate here", "an edit with another organisation's coordinator grant");

    let users_organizations = zome_index(&conductors[2], &mallory, "users_organizations_integrity").await;
    let forged_link = reason(
        conductors[2]
            .call_fallible::<_, ActionHash>(
                &mallory.zome("forge"),
                "forge_link",
                serde_json::json!({
                    "base": org,
                    "target": users[2],
                    "zome_index": users_organizations,
                    "link_type": ORGANIZATION_COORDINATORS_LINK,
                    "tag": her_grant.get_raw_39(),
                }),
            )
            .await,
    );
    refused(&forged_link, "changing an organisation's coordinators is a role act", "a coordinator link with another organisation's grant");

    // The member link runs the same rule.
    let forged_member = forge_link(
        &conductors[2],
        &mallory,
        org.clone().into(),
        users[2].clone().into(),
        users_organizations,
        ORGANIZATION_MEMBERS_LINK,
        her_grant.get_raw_39().to_vec(),
    )
    .await;
    refused(&forged_member, "changing an organisation's members is a role act", "a member link with another organisation's grant");

    // A coordinator link starts at an organisation.
    let from_a_user = forge_link(
        &conductors[2],
        &mallory,
        users[2].clone().into(),
        users[2].clone().into(),
        users_organizations,
        ORGANIZATION_COORDINATORS_LINK,
        her_grant.get_raw_39().to_vec(),
    )
    .await;
    refused(&from_a_user, "a link to an organisation's coordinators starts at the organisation", "a coordinator link that starts at a user");

    // Her grant is good for her own organisation, and a coordinator link there
    // still has to point at a user.
    let not_a_user = reason(
        conductors[2]
            .call_fallible::<_, ActionHash>(
                &mallory.zome("forge"),
                "forge_link",
                serde_json::json!({
                    "base": hers,
                    "target": org,
                    "zome_index": users_organizations,
                    "link_type": ORGANIZATION_COORDINATORS_LINK,
                    "tag": her_grant.get_raw_39(),
                }),
            )
            .await,
    );
    refused(&not_a_user, "a link to an organisation's coordinators points at a user", "a coordinator link that points at an organisation");

    // Bob's own edit, now that it is approved, carries his coordinator grant.
    let by_bob: Record = conductors[1]
        .call(
            &bob.zome("users_organizations"),
            "update_organization",
            serde_json::json!({
                "original_action_hash": org,
                "previous_action_hash": org,
                "updated_organization": sample_organization("Bob's, by Bob"),
            }),
        )
        .await;
    let bobs: Organization = by_bob.entry().to_app_option().unwrap().expect("an organisation");
    let bobs_grant = grant_for_role(&conductors[1], bob, bob.agent_pubkey(), "org_coordinator").await;
    assert_eq!(
        bobs.grant,
        Some(bobs_grant.clone()),
        "after approval the creator's edit carries his coordinator grant"
    );
    // Alice updates Bob's revision, so it has to have reached her first.
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let by_alice: Record = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "update_organization",
            serde_json::json!({
                "original_action_hash": org,
                "previous_action_hash": by_bob.action_address(),
                "updated_organization": sample_organization("Bob's, tidied"),
            }),
        )
        .await;
    let written: Organization = by_alice.entry().to_app_option().unwrap().expect("an organisation");
    assert!(written.grant.is_some(), "the administrator's edit carries her grant");

    // Alice revokes Bob's coordinator grant on its own. His coordinator link
    // stays, so he is still listed, and holds no grant.
    let _: ActionHash = conductors[0]
        .call(
            &alice.zome("administration"),
            "revoke_role",
            serde_json::json!({ "grant": bobs_grant, "reason": "revoked on its own" }),
        )
        .await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    assert!(is_coordinator(&conductors[1], bob, &org, &users[1]).await);
    assert!(
        grant_over(&conductors[1], bob, bob.agent_pubkey(), "Dissolve", &org)
            .await
            .is_none(),
        "the revoked grant no longer answers"
    );
    // Adding him again writes the grant back and leaves the link alone.
    let restored: bool = conductors[0]
        .call(
            &alice.zome("users_organizations"),
            "add_coordinator_to_organization",
            pair(&org, &users[1]),
        )
        .await;
    assert!(restored);
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    assert!(
        grant_over(&conductors[1], bob, bob.agent_pubkey(), "Dissolve", &org)
            .await
            .is_some(),
        "a listed coordinator with no grant gets one back"
    );
    let again = reason(
        conductors[0]
            .call_fallible::<_, bool>(
                &alice.zome("users_organizations"),
                "add_coordinator_to_organization",
                pair(&org, &users[1]),
            )
            .await,
    );
    match again {
        Ok(_) => panic!("adding a coordinator who holds the grant and the link should be refused"),
        Err(text) => assert!(
            text.contains("Already a coordinator"),
            "adding a coordinator twice should be refused as already one; got {text}"
        ),
    }
}

/// An offer carries the member grant its author holds, as a request does.
///
/// `offers_integrity` runs the same rule as `requests_integrity`; this is the
/// forged write that shows it, so the two listing types cannot drift apart.
///
/// **To make this go red:** make `validate_offer_grant` in
/// `offers_integrity/src/offer.rs` return `Valid` for a create (both forged
/// creates are then written) or for an update (the forged edit is).
#[tokio::test(flavor = "multi_thread")]
async fn an_offer_carries_the_member_grant_its_author_holds() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let offers = zome_index(&conductors[2], &mallory, "offers_integrity").await;

    let no_grant = forge_entry(&conductors[2], &mallory, offers, OFFER, an_offer("no grant", None)).await;
    refused(&no_grant, "needs a grant for Participate", "an offer with no grant");

    let bobs = grant_for_role(&conductors[1], bob, bob.agent_pubkey(), "member").await;
    let borrowed = forge_entry(&conductors[2], &mallory, offers, OFFER, an_offer("borrowed", Some(bobs))).await;
    refused(&borrowed, "held by someone else", "an offer with Bob's grant");

    let mine = grant_for_role(&conductors[2], &mallory, mallory.agent_pubkey(), "member").await;
    let honest = forge_entry(&conductors[2], &mallory, offers, OFFER, an_offer("honest", Some(mine))).await;
    let hash = honest.unwrap_or_else(|e| panic!("an offer with its author's member grant should be written; got {e}"));
    await_consistency_s(30, [alice, bob, &mallory]).await.unwrap();
    let read: Option<Record> = conductors[0]
        .call(&alice.zome("offers"), "get_offer", hash)
        .await;
    assert!(read.is_some(), "Alice should read the offer Mallory wrote with her grant");

    // And an offer is changed by its author or an administrator, as a request is.
    let st = a_service_type(&conductors[0], alice, "Gardening").await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let bobs_offer: Record = conductors[1]
        .call(&bob.zome("offers"), "create_offer", sample_offer("Bob's offer", st))
        .await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let forged = forge_update(
        &conductors[2],
        &mallory,
        bobs_offer.action_address(),
        an_offer("Mallory's edit", None),
    )
    .await;
    refused(&forged, "needs a grant for Administer", "an edit of an offer by a member who is not its author");
}

/// An interest carries the member grant its author holds: showing interest in
/// a listing is the first act of an exchange, and an accepted member's.
///
/// Mallory forges three interests in a real listing, all naming her own user:
/// with no grant, with Bob's, and with her own. Only the last is written.
///
/// **To make this go red:** remove the `check_act` call from
/// `validate_interest` in `exchanges_integrity/src/lib.rs`. Both forgeries
/// are then written.
#[tokio::test(flavor = "multi_thread")]
async fn an_interest_carries_the_member_grant_its_author_holds() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let requests = zome_index(&conductors[2], &mallory, "requests_integrity").await;
    let exchanges = zome_index(&conductors[2], &mallory, "exchanges_integrity").await;
    let mine = grant_for_role(&conductors[2], &mallory, mallory.agent_pubkey(), "member").await;
    let bobs = grant_for_role(&conductors[1], bob, bob.agent_pubkey(), "member").await;

    // A real listing to be interested in.
    let listing = forge_entry(
        &conductors[2],
        &mallory,
        requests,
        REQUEST,
        a_request("a listing", Some(mine.clone())),
    )
    .await
    .unwrap_or_else(|e| panic!("the listing should be written; got {e}"));
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    let interest = |grant: Option<ActionHash>| Interest {
        listing: listing.clone(),
        listing_type: "Request".to_string(),
        user: users[2].clone(),
        grant,
    };

    let no_grant = forge_entry(&conductors[2], &mallory, exchanges, INTEREST, interest(None)).await;
    refused(
        &no_grant,
        "an interest is a role act: this write needs a grant for Participate",
        "an interest with no grant",
    );

    let borrowed = forge_entry(&conductors[2], &mallory, exchanges, INTEREST, interest(Some(bobs))).await;
    refused(
        &borrowed,
        "an interest is a role act: the grant carried is held by someone else",
        "an interest with Bob's grant",
    );

    let honest = forge_entry(&conductors[2], &mallory, exchanges, INTEREST, interest(Some(mine))).await;
    honest.unwrap_or_else(|e| panic!("an interest with its author's member grant should be written; got {e}"));
    await_consistency_s(30, [alice, bob, &mallory]).await.unwrap();
}

/// A service type and a medium of exchange are changed on an admin grant, and
/// a member grant, which is enough to suggest one, is not enough to change one.
///
/// Alice creates one of each. Mallory, an accepted member, forges an update of
/// each carrying her own member grant. Both are refused for the role.
///
/// **To make this go red:** in `validate_service_type_grant`
/// (`service_types_integrity/src/lib.rs`) or `validate_medium_of_exchange_grant`
/// (`mediums_of_exchange_integrity/src/lib.rs`), check the update for
/// `Ability::Participate` in place of `Ability::Administer`. That forged
/// update is then written.
#[tokio::test(flavor = "multi_thread")]
async fn a_service_type_and_a_medium_of_exchange_are_changed_on_an_admin_grant_only() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let service_type = a_service_type(&conductors[0], alice, "Gardening").await;
    let medium: Record = conductors[0]
        .call(
            &alice.zome("mediums_of_exchange"),
            "create_medium_of_exchange",
            sample_medium_of_exchange("HRS", "Hours"),
        )
        .await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let mine = grant_for_role(&conductors[2], &mallory, mallory.agent_pubkey(), "member").await;

    let forged_service_type = forge_update(
        &conductors[2],
        &mallory,
        &service_type,
        ServiceType {
            name: "Gardening, taken over".to_string(),
            description: "Rewritten by a member who is not an administrator".to_string(),
            technical: false,
            grant: Some(mine.clone()),
        },
    )
    .await;
    refused(
        &forged_service_type,
        "Changing a service type is a role act: a member grant does not cover Administer here",
        "an update of a service type on a member grant",
    );

    let forged_medium = forge_update(
        &conductors[2],
        &mallory,
        medium.action_address(),
        MediumWithGrant {
            code: "HRS".to_string(),
            name: "Hours, taken over".to_string(),
            description: None,
            exchange_type: "currency".to_string(),
            resource_spec_hrea_id: None,
            grant: Some(mine),
        },
    )
    .await;
    refused(
        &forged_medium,
        "Changing a medium of exchange is a role act: a member grant does not cover Administer here",
        "an update of a medium of exchange on a member grant",
    );
}

/// Approval makes the creator coordinator once. A creator who has since been
/// removed as coordinator is not made one again when the organisation comes
/// back from a suspension, and cannot delete it as its creator either.
///
/// Bob founds an organisation and Alice approves it. Bob makes Mallory a
/// coordinator; Mallory removes Bob. Alice suspends the organisation and
/// accepts it again. Bob is still not a coordinator; Mallory still is.
///
/// Between the two, Bob's edit of it through the app is refused: from the
/// first approval on, an edit rests on a grant, the creator's included.
///
/// **To make this go red:** in `approve_organization`
/// (`coordinator/administration/src/status.rs`), ask `live_grants_of` for a
/// coordinator grant in place of `was_ever_granted`. Bob's revoked grant is
/// then not counted, and the second approval makes him coordinator again. Or,
/// in `update_organization`, let the creator through whether or not the
/// organisation has a coordinator: Bob's edit is then written.
#[tokio::test(flavor = "multi_thread")]
async fn approval_makes_the_creator_coordinator_once() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;

    let org: Record = conductors[1]
        .call(&bob.zome("users_organizations"), "create_organization", sample_organization("Bob's"))
        .await;
    let org = org.action_address().clone();
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    accept_entity(&conductors[0], alice, ENTITY_ORGANIZATIONS, org.clone()).await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    assert!(
        is_coordinator(&conductors[1], bob, &org, &users[1]).await,
        "the first approval makes the creator coordinator"
    );

    // Bob makes Mallory a coordinator, on his own grant.
    let added: bool = conductors[1]
        .call(
            &bob.zome("users_organizations"),
            "add_coordinator_to_organization",
            pair(&org, &users[2]),
        )
        .await;
    assert!(added);
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    assert!(
        grant_over(&conductors[2], &mallory, mallory.agent_pubkey(), "Coordinate", &org)
            .await
            .is_some(),
        "a coordinator added by a coordinator holds a grant for the organisation"
    );

    // Mallory removes Bob, on hers: his grant is revoked and his link goes.
    let removed: bool = conductors[2]
        .call(
            &mallory.zome("users_organizations"),
            "remove_organization_coordinator",
            pair(&org, &users[1]),
        )
        .await;
    assert!(removed);
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    assert!(!is_coordinator(&conductors[1], bob, &org, &users[1]).await);
    assert!(
        grant_over(&conductors[1], bob, bob.agent_pubkey(), "Coordinate", &org)
            .await
            .is_none(),
        "a removed coordinator holds no live grant for the organisation"
    );

    // Its creator, no longer a coordinator, no longer edits it.
    let edit_by_its_creator: Result<Record, String> = reason(
        conductors[1]
            .call_fallible(
                &bob.zome("users_organizations"),
                "update_organization",
                serde_json::json!({
                    "original_action_hash": org,
                    "previous_action_hash": org,
                    "updated_organization": sample_organization("Bob's, again"),
                }),
            )
            .await,
    );
    match edit_by_its_creator {
        Ok(record) => panic!(
            "an edit by a creator who is no longer a coordinator should be refused, but was written as {}",
            record.action_address()
        ),
        Err(text) => assert!(
            text.contains("Not a coordinator"),
            "an edit by a creator who is no longer a coordinator should be refused as not a coordinator; got {text}"
        ),
    }

    // Suspended. Its creator, no longer a coordinator, cannot delete it.
    set_organization_status(
        &conductors[0],
        alice,
        &org,
        "suspended indefinitely",
        Some("under review"),
    )
    .await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let by_its_creator = delete_organization(&conductors[1], bob, &org).await;
    refused(
        &by_its_creator,
        "Not a coordinator",
        "a delete by a creator who is no longer a coordinator",
    );

    // Accepted again: the second approval gives Bob nothing back.
    accept_entity(&conductors[0], alice, ENTITY_ORGANIZATIONS, org.clone()).await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    assert!(
        !is_coordinator(&conductors[1], bob, &org, &users[1]).await,
        "a second approval must not make a removed creator coordinator again"
    );
    assert!(
        grant_over(&conductors[1], bob, bob.agent_pubkey(), "Coordinate", &org)
            .await
            .is_none(),
        "a second approval must not write the removed creator a new grant"
    );
    assert!(
        is_coordinator(&conductors[2], &mallory, &org, &users[2]).await,
        "the coordinator who stayed is still one"
    );
    assert!(
        grant_over(&conductors[2], &mallory, mallory.agent_pubkey(), "Coordinate", &org)
            .await
            .is_some(),
        "and still holds her grant"
    );
}

/// Who deletes an organisation: a coordinator of it, alone, or the creator of
/// a proposal that was never approved. Nobody outside it, an administrator
/// included.
///
/// Bob proposes an organisation. Mallory, a member, and Alice, the
/// administrator, are each refused; Bob withdraws it himself. He proposes a
/// second, Alice approves it and is still refused; Bob makes Mallory a
/// coordinator and she deletes it on her own. Both coordinator grants are
/// revoked with it.
///
/// **To make this go red:** in `roles_for` (`utils/src/grants.rs`), add
/// `Role::Admin` to `Ability::Dissolve`. Alice's delete of the approved
/// organisation then goes through. Or drop the creator's branch from
/// `require_dissolve` in `coordinator/users_organizations/src/organization.rs`:
/// Bob can then not withdraw his own proposal.
#[tokio::test(flavor = "multi_thread")]
async fn an_organisation_is_deleted_by_a_coordinator_alone_and_by_nobody_outside_it() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;

    // A proposal, not yet approved.
    let proposal: Record = conductors[1]
        .call(&bob.zome("users_organizations"), "create_organization", sample_organization("Proposed"))
        .await;
    let proposal = proposal.action_address().clone();
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    let by_a_member = delete_organization(&conductors[2], &mallory, &proposal).await;
    refused(&by_a_member, "Not a coordinator", "a delete of someone else's proposal");
    let by_the_administrator = delete_organization(&conductors[0], alice, &proposal).await;
    refused(
        &by_the_administrator,
        "Not a coordinator",
        "an administrator's delete of a proposal",
    );
    delete_organization(&conductors[1], bob, &proposal)
        .await
        .unwrap_or_else(|e| panic!("its creator should be able to withdraw a proposal; got {e}"));
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    // An approved organisation.
    let org: Record = conductors[1]
        .call(&bob.zome("users_organizations"), "create_organization", sample_organization("Approved"))
        .await;
    let org = org.action_address().clone();
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    accept_entity(&conductors[0], alice, ENTITY_ORGANIZATIONS, org.clone()).await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    assert!(
        grant_over(&conductors[1], bob, bob.agent_pubkey(), "Dissolve", &org)
            .await
            .is_some(),
        "its coordinator may delete it"
    );
    assert!(
        grant_over(&conductors[0], alice, alice.agent_pubkey(), "Dissolve", &org)
            .await
            .is_none(),
        "an administrator's grant does not cover deleting an organisation"
    );
    let by_the_administrator = delete_organization(&conductors[0], alice, &org).await;
    refused(
        &by_the_administrator,
        "Not a coordinator",
        "an administrator's delete of an approved organisation",
    );

    // A second coordinator, who is not its creator, deletes it alone.
    let added: bool = conductors[1]
        .call(
            &bob.zome("users_organizations"),
            "add_coordinator_to_organization",
            pair(&org, &users[2]),
        )
        .await;
    assert!(added);
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    delete_organization(&conductors[2], &mallory, &org)
        .await
        .unwrap_or_else(|e| panic!("a coordinator should be able to delete the organisation alone; got {e}"));
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    for (conductor, cell, who) in [(&conductors[1], bob, "Bob"), (&conductors[2], &mallory, "Mallory")] {
        assert!(
            grant_over(conductor, cell, cell.agent_pubkey(), "Coordinate", &org)
                .await
                .is_none(),
            "{who}'s coordinator grant should be revoked with the organisation"
        );
    }
}

/// The link from a record to one of its updates is what readers follow to the
/// latest revision. It is never deleted, and it is only ever the real update's
/// author pointing the record's original at that update.
///
/// Bob's organisation is approved and edited once, and Bob edits his profile
/// once, so each has an update link. Mallory, past the coordinator:
///
/// - deletes each update link: refused;
/// - points Bob's organisation at a user, and at an organisation of her own
///   (a create, not an update): refused;
/// - points it at an update of her own organisation: refused, another chain;
/// - points it at Bob's real update, as a newer link: refused, not hers;
/// - points her own user at Bob's organisation: refused.
///
/// **To make this go red:** in `users_organizations_integrity/src/lib.rs`,
/// remove an update-link arm under `OpLink::DeleteLink` (that delete is then
/// written), or return `Valid` at the top of `validate_update_link` (every
/// forged link is).
#[tokio::test(flavor = "multi_thread")]
async fn an_update_link_is_never_deleted_and_points_at_a_real_update_by_its_author() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let users_organizations = zome_index(&conductors[2], &mallory, "users_organizations_integrity").await;

    // Bob's organisation, approved, edited once.
    let created: Record = conductors[1]
        .call(&bob.zome("users_organizations"), "create_organization", sample_organization("Bob's"))
        .await;
    let org = created.action_address().clone();
    // Mallory's own, edited once while it is still her proposal.
    let hers: Record = conductors[2]
        .call(&mallory.zome("users_organizations"), "create_organization", sample_organization("Mallory's"))
        .await;
    let hers = hers.action_address().clone();
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    accept_entity(&conductors[0], alice, ENTITY_ORGANIZATIONS, org.clone()).await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    let bobs_update: Record = conductors[1]
        .call(
            &bob.zome("users_organizations"),
            "update_organization",
            serde_json::json!({
                "original_action_hash": org,
                "previous_action_hash": org,
                "updated_organization": sample_organization("Bob's, renamed"),
            }),
        )
        .await;
    let bobs_update = bobs_update.action_address().clone();
    let her_update: Record = conductors[2]
        .call(
            &mallory.zome("users_organizations"),
            "update_organization",
            serde_json::json!({
                "original_action_hash": hers,
                "previous_action_hash": hers,
                "updated_organization": sample_organization("Mallory's, renamed"),
            }),
        )
        .await;
    let her_update = her_update.action_address().clone();
    // Bob edits his profile once.
    let _: Record = conductors[1]
        .call(
            &bob.zome("users_organizations"),
            "update_user",
            serde_json::json!({
                "original_action_hash": users[1],
                "previous_action_hash": users[1],
                "updated_user": sample_user("Bob, renamed"),
            }),
        )
        .await;
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    // Neither update link is deleted.
    for (base, link_type, expected, what) in [
        (
            &org,
            ORGANIZATION_UPDATES_LINK,
            "OrganizationUpdates links cannot be deleted",
            "a delete of an organisation's update link",
        ),
        (
            &users[1],
            USER_UPDATES_LINK,
            "UserUpdates links cannot be deleted",
            "a delete of a user's update link",
        ),
    ] {
        let links = links_of(&conductors[2], &mallory, base.clone().into(), users_organizations, link_type).await;
        assert_eq!(links.len(), 1, "one edit, one update link ({what})");
        let deleted = forge_delete_link(&conductors[2], &mallory, links[0].create_link_hash.clone()).await;
        refused(&deleted, expected, what);
    }

    // Forged update links from Bob's organisation.
    let from_bobs = |target: ActionHash| {
        forge_link(
            &conductors[2],
            &mallory,
            org.clone().into(),
            target.into(),
            users_organizations,
            ORGANIZATION_UPDATES_LINK,
            vec![],
        )
    };
    refused(
        &from_bobs(users[2].clone()).await,
        "an OrganizationUpdates link points at an update of an Organization",
        "an organisation update link that points at a user",
    );
    refused(
        &from_bobs(hers.clone()).await,
        "an OrganizationUpdates link points at an update of an Organization",
        "an organisation update link that points at another organisation's create",
    );
    refused(
        &from_bobs(her_update).await,
        "an OrganizationUpdates link points at an update of the record it starts at",
        "an organisation update link that points at an update of another organisation",
    );
    refused(
        &from_bobs(bobs_update).await,
        "an OrganizationUpdates link is written by the author of the update it points at",
        "a second link to Bob's update, written by Mallory",
    );

    let to_an_organisation = forge_link(
        &conductors[2],
        &mallory,
        users[2].clone().into(),
        org.clone().into(),
        users_organizations,
        USER_UPDATES_LINK,
        vec![],
    )
    .await;
    refused(
        &to_an_organisation,
        "a UserUpdates link points at an update of a User",
        "a user update link that points at an organisation",
    );
}

/// A status is never deleted, by anyone: the delete is refused by validation.
#[tokio::test(flavor = "multi_thread")]
async fn a_status_is_never_deleted() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;

    let status: Option<Record> = conductors[1]
        .call(
            &mallory.zome("administration"),
            "get_latest_status_record_for_entity",
            serde_json::json!({ "entity": ENTITY_USERS, "entity_original_action_hash": users[1] }),
        )
        .await;
    let status = status.expect("Mallory has a status").action_address().clone();
    let deleted = reason(
        conductors[1]
            .call_fallible::<_, ActionHash>(&mallory.zome("forge"), "forge_delete", status)
            .await,
    );
    refused(&deleted, "Status cannot be deleted", "deleting a status");
}

/// Removal never undoes a grant: a revoked administrator's grant still
/// validates a forged write, which is a known limit. The app is
/// where removal bites: `can` returns none and the coordinator refuses them.
#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_grant_still_validates_but_the_app_refuses_its_holder() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;

    let mallory_admin = EntityActionHashAgents {
        entity: ENTITY_NETWORK.to_string(),
        entity_original_action_hash: users[1].clone(),
        agent_pubkeys: vec![mallory.agent_pubkey().clone()],
    };
    conductors[0]
        .call::<_, bool>(&alice.zome("administration"), "add_administrator", mallory_admin.clone())
        .await;
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    let admin_grant = grant_for_role(&conductors[1], &mallory, mallory.agent_pubkey(), "admin").await;
    conductors[0]
        .call::<_, bool>(&alice.zome("administration"), "remove_administrator", mallory_admin)
        .await;
    await_consistency_s(15, [alice, &mallory]).await.unwrap();

    let can: Option<ActionHash> = conductors[1]
        .call(
            &mallory.zome("administration"),
            "can",
            serde_json::json!({ "agent": mallory.agent_pubkey(), "ability": "Administer", "scope": null }),
        )
        .await;
    assert!(can.is_none(), "`can` ignores a revoked grant");
    let through_the_app = reason(
        conductors[1]
            .call_fallible::<_, Record>(
                &mallory.zome("service_types"),
                "create_service_type",
                serde_json::json!({ "service_type": { "name": "Lifts", "description": "To the station", "technical": false } }),
            )
            .await,
    );
    match through_the_app {
        Ok(record) => panic!(
            "the coordinator should refuse a removed administrator, but wrote {}",
            record.action_address()
        ),
        Err(text) => assert!(
            text.contains("Unauthorized"),
            "the coordinator should refuse a removed administrator as unauthorized; got {text}"
        ),
    }

    // The limit: validation cannot see the revocation.
    let service_types = zome_index(&conductors[1], &mallory, "service_types_integrity").await;
    let forged = forge_entry(
        &conductors[1],
        &mallory,
        service_types,
        SERVICE_TYPE,
        ServiceType {
            name: "Lifts".to_string(),
            description: "forced through after removal".to_string(),
            technical: false,
            grant: Some(admin_grant),
        },
    )
    .await;
    assert!(
        forged.is_ok(),
        "a forged write under a revoked grant still validates; that is the stated limit, caught on read. Got {forged:?}"
    );
}

/// With a progenitor key in the DNA properties, a root grant is the
/// progenitor's signature and nobody else's.
#[tokio::test(flavor = "multi_thread")]
async fn with_a_progenitor_key_a_root_signed_by_someone_else_is_refused() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let administration = zome_index(&conductors[1], &mallory, "administration_integrity").await;

    let body = GrantBody {
        role: "admin".to_string(),
        holder: mallory.agent_pubkey().clone(),
        scope: None,
    };
    let bytes = holochain_serialized_bytes::encode(&body).expect("the body serializes");
    let signature = conductors[1]
        .keystore()
        .sign(mallory.agent_pubkey().clone(), bytes.into())
        .await
        .expect("Mallory signs with her own key");
    let forged = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: body.role,
            holder: body.holder,
            scope: body.scope,
            authority: Authority::Progenitor { signature },
        },
    )
    .await;
    refused(&forged, "not signed by the progenitor key", "a root grant Mallory signed herself");

    // Alice's own root, written at bootstrap, is what everything rests on.
    let alices = grants_of(&conductors[0], alice, alice.agent_pubkey()).await;
    assert!(
        alices.iter().any(|(_, g)| g.role == "admin" && matches!(g.authority, Authority::Progenitor { .. })),
        "the progenitor's admin grant rests on her signature; got {alices:?}"
    );
}

/// With no key configured, as in development, the root is accepted: the
/// properties are part of the DNA hash, so this is a different network from
/// any that has a key.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_progenitor_key_the_root_is_accepted() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, false).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let administration = zome_index(&conductors[1], &mallory, "administration_integrity").await;

    let forged = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "admin".to_string(),
            holder: mallory.agent_pubkey().clone(),
            scope: None,
            authority: Authority::Progenitor {
                signature: Signature([0; 64]),
            },
        },
    )
    .await;
    assert!(forged.is_ok(), "without a key the root is accepted; got {forged:?}");
}

/// A network without the stewarding module has no steward role. Mallory
/// holds an admin grant, which may grant steward on a network that has the
/// module, and forges a steward grant resting on it: refused, because this DNA
/// has no `stewarding_integrity` zome.
#[tokio::test(flavor = "multi_thread")]
async fn without_stewarding_a_steward_grant_is_refused() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, false).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let administration = zome_index(&conductors[1], &mallory, "administration_integrity").await;

    // With no progenitor key the root is accepted, so Mallory's admin grant stands.
    let admin = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "admin".to_string(),
            holder: mallory.agent_pubkey().clone(),
            scope: None,
            authority: Authority::Progenitor {
                signature: Signature([0; 64]),
            },
        },
    )
    .await
    .expect("without a key Mallory's root admin grant is accepted");

    let steward = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "steward".to_string(),
            holder: mallory.agent_pubkey().clone(),
            scope: None,
            authority: Authority::Grant(admin),
        },
    )
    .await;
    refused(
        &steward,
        "needs the stewarding module",
        "a steward grant on a network without stewarding",
    );
}

/// The grant indexes are what `can` reads, so a tombstone on one is refused.
/// Alice revokes Mallory's member grant; Mallory cannot tombstone the link
/// that records the revocation and come back, and `get_agent_grants` still
/// says she is revoked. Then she cannot hide her own index either (which
/// would lock an honest holder out the same way). The revocation comes
/// first so that the final read goes through an intact index: with the
/// rule gone, the comeback is what that read shows.
///
/// **To make it go red:** in `administration_integrity/src/lib.rs`, the
/// `DeleteLink` match, remove the `AgentGrants | AllGrants | GrantRevocations`
/// arm so those deletes fall through to `Valid`. The revocation tombstone is
/// written; with the first `refused` off as well, `get_agent_grants` returns
/// Mallory's revoked member grant as live again (Aria, 4 November, R1c).
#[tokio::test(flavor = "multi_thread")]
async fn a_grant_index_is_never_tombstoned() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, false).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let administration = zome_index(&conductors[1], &mallory, "administration_integrity").await;
    let me = mallory.agent_pubkey().clone();

    // Acceptance gave Mallory a member grant, indexed from her key.
    let mine = grants_of(&conductors[1], &mallory, &me).await;
    let (grant, _) = mine
        .iter()
        .find(|(_, g)| g.role == "member")
        .cloned()
        .expect("acceptance issued a member grant");

    // Alice revokes the grant; the revocation hangs from it as a link.
    conductors[0]
        .call::<_, ActionHash>(
            &alice.zome("administration"),
            "revoke_role",
            serde_json::json!({ "grant": grant, "reason": "a test" }),
        )
        .await;
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    let revocations =
        links_of(&conductors[1], &mallory, grant.clone().into(), administration, GRANT_REVOCATIONS_LINK).await;
    let revocation_link = revocations
        .first()
        .expect("the revocation is linked from the grant")
        .create_link_hash
        .clone();

    let undone = forge_delete_link(&conductors[1], &mallory, revocation_link).await;
    refused(&undone, "never tombstoned", "tombstoning a revocation link");

    let live = grants_of(&conductors[1], &mallory, &me).await;
    assert!(
        !live.iter().any(|(h, _)| *h == grant),
        "the revoked member grant stays revoked; live grants: {live:?}"
    );

    // Her own index link, which `can` would read, is a record too.
    let index = links_of(&conductors[1], &mallory, me.clone().into(), administration, AGENT_GRANTS_LINK).await;
    let index_link = index
        .iter()
        .find(|l| l.target == grant.clone().into())
        .expect("the member grant is still indexed from Mallory's key")
        .create_link_hash
        .clone();
    let hidden = forge_delete_link(&conductors[1], &mallory, index_link).await;
    refused(&hidden, "never tombstoned", "tombstoning a holder's grant index");
}

/// A grant is a record: Mallory cannot update her member grant any more than
/// delete it. An update to the same entry is refused, as one to a different
/// role would be.
///
/// **To make it go red:** in `administration_integrity/src/lib.rs`,
/// `validate_entry`, remove the `if is_update` arm for `RoleGrant` and
/// `RoleRevocation`: the update is validated as a fresh grant and written.
#[tokio::test(flavor = "multi_thread")]
async fn a_grant_is_never_updated() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, false).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let me = mallory.agent_pubkey().clone();

    let mine = grants_of(&conductors[1], &mallory, &me).await;
    let (grant, entry) = mine
        .iter()
        .find(|(_, g)| g.role == "member")
        .cloned()
        .expect("acceptance issued a member grant");

    let rewritten = forge_update(&conductors[1], &mallory, &grant, entry).await;
    refused(&rewritten, "never updated", "updating a grant to itself");
}

/// An issuer cannot rewrite a grant they issued either. Mallory, holding a
/// root admin grant (no key: any root is accepted), issues Alice a member
/// grant resting on it, the honest shape; an update of that grant is
/// refused. This is the case the `is_update` arm alone guards: a self-update
/// is also caught by "written by the holder of the grant it rests on", but
/// the issuer *is* that holder (Aria, 4 November, R2).
///
/// **To make it go red:** the same edit as `a_grant_is_never_updated`; the
/// update is validated as a fresh grant, which the issuer may write, and is
/// written.
#[tokio::test(flavor = "multi_thread")]
async fn an_issuer_cannot_rewrite_a_grant_they_issued() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, false).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let administration = zome_index(&conductors[1], &mallory, "administration_integrity").await;

    let root = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "admin".to_string(),
            holder: mallory.agent_pubkey().clone(),
            scope: None,
            authority: Authority::Progenitor { signature: Signature([0; 64]) },
        },
    )
    .await
    .expect("without a key Mallory's root is accepted");
    let issued_entry = RoleGrant {
        role: "member".to_string(),
        holder: alice.agent_pubkey().clone(),
        scope: None,
        authority: Authority::Grant(root),
    };
    let issued = forge_entry(&conductors[1], &mallory, administration, ROLE_GRANT, issued_entry.clone())
        .await
        .expect("a member grant resting on a held admin grant is valid");

    let rewritten = forge_update(&conductors[1], &mallory, &issued, issued_entry).await;
    refused(&rewritten, "never updated", "an issuer updating a grant they issued");
}

/// A status change is a role act: Mallory cannot move her own status past
/// pending, with no grant or with the administrator's grant, which is held
/// by someone else. Each attempt is an update of her real status through the
/// forge, the shape the coordinator writes.
///
/// **To make it go red:** in `administration_integrity/src/status.rs`,
/// `validate_status`, remove the `check_act` block: both updates are written
/// and Mallory reads back as accepted.
#[tokio::test(flavor = "multi_thread")]
async fn a_status_change_carries_the_administrators_grant() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, false).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;

    // Mallory's current status, written by Alice when she accepted her: a real one to rewrite.
    let current = status_of(&conductors[1], &mallory, &users[1]).await;
    let alices = grants_of(&conductors[0], alice, alice.agent_pubkey()).await;
    let (alices_admin, _) = alices
        .iter()
        .find(|(_, g)| g.role == "admin")
        .cloned()
        .expect("Alice holds the admin grant");

    let accepted = |grant: Option<ActionHash>| Status {
        status_type: "accepted".to_string(),
        reason: None,
        suspended_until: None,
        grant,
    };
    let without = forge_update(
        &conductors[1],
        &mallory,
        current.action_address(),
        accepted(None),
    )
    .await;
    refused(&without, "a status change is a role act", "a status change with no grant");

    let borrowed = forge_update(
        &conductors[1],
        &mallory,
        current.action_address(),
        accepted(Some(alices_admin)),
    )
    .await;
    refused(
        &borrowed,
        "held by someone else",
        "a status change carrying the administrator's grant",
    );
}

/// With a progenitor key, a root grant is written by the progenitor and
/// nobody else, even with the progenitor's own signature on it: the
/// signature covers only the body, so a signed body written again by its
/// holder would be a second grant that no revocation names.
///
/// **To make it go red:** in `utils/src/grants.rs`, `root_is_valid`, remove
/// the `author != &progenitor` check: Alice's signature verifies and the
/// grant is written by Mallory.
#[tokio::test(flavor = "multi_thread")]
async fn with_a_progenitor_key_the_root_is_written_by_the_progenitor() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let administration = zome_index(&conductors[1], &mallory, "administration_integrity").await;

    let body = GrantBody {
        role: "admin".to_string(),
        holder: mallory.agent_pubkey().clone(),
        scope: None,
    };
    let bytes = holochain_serialized_bytes::encode(&body).expect("the body serializes");
    // The progenitor's real signature over a body naming Mallory.
    let signature = conductors[0]
        .keystore()
        .sign(alice.agent_pubkey().clone(), bytes.into())
        .await
        .expect("Alice signs with the progenitor key");
    let forged = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: body.role,
            holder: body.holder,
            scope: body.scope,
            authority: Authority::Progenitor { signature },
        },
    )
    .await;
    refused(&forged, "written by the progenitor", "a root grant Mallory wrote with Alice's signature");
}

/// Mirror of the messaging coordinator's `InboxEntry`, enough to see who wrote each one.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "type")]
enum InboxEntry {
    Read(InboxMessage),
    Unreadable { from: AgentPubKey },
}

#[derive(Debug, serde::Deserialize)]
struct InboxMessage {
    from: AgentPubKey,
}

impl InboxEntry {
    fn from(&self) -> &AgentPubKey {
        match self {
            InboxEntry::Read(m) => &m.from,
            InboxEntry::Unreadable { from } => from,
        }
    }
}

async fn inbox_authors(conductor: &SweetConductor, cell: &SweetCell) -> Vec<AgentPubKey> {
    let inbox: Vec<InboxEntry> = conductor.call(&cell.zome("messaging"), "get_inbox", ()).await;
    inbox.iter().map(|entry| entry.from().clone()).collect()
}

/// While a member is not accepted, only an administrator reaches their inbox.
///
/// `send_message` refuses a non-administrator writing to a member who is not
/// accepted, but a modified client can skip it: Mallory, accepted and holding
/// her own member grant, forges a message and an `Inbox` link to Carol, who is
/// still pending. Validation lets both through (the grant is hers), so the rule
/// has to hold where Carol reads. Two controls show it holds for that reason:
/// Alice's message, an administrator's, does reach pending Carol; and once
/// Carol is accepted, Mallory's forged message is shown.
///
/// **To make this go red:** remove the `restricted` check in
/// `read_inbox_entries` (coordinator `messaging/src/inbox.rs`). Pending Carol
/// then sees Mallory's message.
#[tokio::test(flavor = "multi_thread")]
async fn a_member_who_is_not_accepted_hears_only_from_administrators() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(3, true).await;
    let (alice, bob, carol) = (&cells[0], &cells[1], &cells[2]);
    let users = everyone_accepted(&conductors, &[alice, bob]).await;

    // Carol applies and stays pending; Mallory applies and is accepted.
    conductors[2]
        .call::<_, Record>(&carol.zome("users_organizations"), "create_user", sample_user("Carol"))
        .await;
    conductors[3]
        .call::<_, Record>(&mallory.zome("users_organizations"), "create_user", sample_user("Mallory"))
        .await;
    await_consistency_s(15, [alice, bob, carol, &mallory]).await.unwrap();
    let carols_user = user_of(&conductors[2], carol).await;
    let mallorys_user = user_of(&conductors[3], &mallory).await;
    accept_entity(&conductors[0], alice, ENTITY_USERS, mallorys_user).await;
    await_consistency_s(15, [alice, bob, carol, &mallory]).await.unwrap();

    // Control: an administrator may write to a member who is not accepted.
    let _: Vec<SentMessage> = conductors[0]
        .call(
            &alice.zome("messaging"),
            "send_message",
            SendMessageInput { to_user: carols_user.clone(), content: "welcome, Carol".to_string() },
        )
        .await;

    // The app refuses Mallory, who is no administrator.
    let through_the_app: Result<Vec<SentMessage>, String> = reason(
        conductors[3]
            .call_fallible(
                &mallory.zome("messaging"),
                "send_message",
                SendMessageInput { to_user: carols_user.clone(), content: "hello".to_string() },
            )
            .await,
    );
    assert!(
        through_the_app.as_ref().is_err_and(|e| e.contains("not accepted yet")),
        "the app should refuse a member writing to a pending member; got {through_the_app:?}"
    );

    // So she forges it: a real ciphertext of hers (sent to Bob), stored again with her
    // own grant, and an Inbox link at Carol's key. Both pass validation.
    let sent: Vec<SentMessage> = conductors[3]
        .call(
            &mallory.zome("messaging"),
            "send_message",
            SendMessageInput { to_user: users[1].clone(), content: "a ciphertext to reuse".to_string() },
        )
        .await;
    let record: Option<Record> = conductors[3]
        .call(&mallory.zome("forge"), "forge_get", sent[0].hash.clone())
        .await;
    let theirs: EncryptedMessage =
        record.expect("her own message").entry().to_app_option().unwrap().expect("an EncryptedMessage");
    let messaging = zome_index(&conductors[3], &mallory, "messaging_integrity").await;
    let grant = grant_for_role(&conductors[3], &mallory, mallory.agent_pubkey(), "member").await;
    let forged = forge_entry(
        &conductors[3],
        &mallory,
        messaging,
        ENCRYPTED_MESSAGE,
        EncryptedMessage { encrypted: theirs.encrypted.clone(), grant: Some(grant) },
    )
    .await
    .unwrap_or_else(|e| panic!("a member's message with her own grant should be written; got {e}"));
    reason(
        conductors[3]
            .call_fallible::<_, ActionHash>(
                &mallory.zome("forge"),
                "forge_link",
                serde_json::json!({
                    "base": AnyLinkableHash::from(carol.agent_pubkey().clone()),
                    "target": AnyLinkableHash::from(forged),
                    "zome_index": messaging,
                    "link_type": INBOX_LINK,
                    "tag": Vec::<u8>::new(),
                }),
            )
            .await,
    )
    .unwrap_or_else(|e| panic!("the forged Inbox link should be written; got {e}"));
    await_consistency_s(30, [alice, bob, carol, &mallory]).await.unwrap();

    let pending = inbox_authors(&conductors[2], carol).await;
    assert!(pending.contains(alice.agent_pubkey()), "pending Carol should see the administrator's message");
    assert!(
        !pending.contains(mallory.agent_pubkey()),
        "pending Carol should not see a message from a member who is not an administrator"
    );

    // Control: accepted, Carol hears from members too, the forged message included.
    accept_entity(&conductors[0], alice, ENTITY_USERS, carols_user).await;
    await_consistency_s(15, [alice, bob, carol, &mallory]).await.unwrap();
    let accepted = inbox_authors(&conductors[2], carol).await;
    assert!(
        accepted.contains(mallory.agent_pubkey()),
        "once accepted, Carol should see Mallory's message; the rule is about her status"
    );
}

/// A revocation link points at a revocation, not at anything shaped like one.
///
/// Mallory, an ordinary member, wants Alice's admin grant to read as revoked.
/// She cannot write a `RoleRevocation`: its rule needs a grant of her own that
/// could have given the role. But anyone may write a pending `Status`, and a
/// pending `Status` with one extra field decodes as a `RoleRevocation` naming
/// Alice's grant. If the `GrantRevocations` link rule reads its target without
/// checking the entry type, the link is written, and `can` treats any such
/// link as a revocation: every administrator can be stripped by any member.
///
/// **To make it go red:** in `utils/src/grants.rs`, `load_revocation`, drop
/// the `is_administration_entry` check, so the target is trusted by shape.
/// The link is written and Alice stops being an administrator (seen at
/// `a1bf2cb6`, before the check existed).
#[tokio::test(flavor = "multi_thread")]
async fn a_revocation_link_points_at_a_real_revocation() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    everyone_accepted(&conductors, &[alice, &mallory]).await;
    let administration = zome_index(&conductors[1], &mallory, "administration_integrity").await;

    let alices_admin = admin_grant_of(&conductors[0], alice, alice.agent_pubkey())
        .await
        .expect("Alice, the progenitor, administers the network");

    // A valid pending status, by its own rules.
    let lookalike = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        STATUS,
        StatusShapedLikeARevocation {
            status_type: "pending".to_string(),
            reason: Some("not a revocation".to_string()),
            suspended_until: None,
            grant: Some(alices_admin.clone()),
            authority: alices_admin.clone(),
        },
    )
    .await
    .expect("a pending status is anyone's to write");

    let linked = forge_link(
        &conductors[1],
        &mallory,
        alices_admin.clone().into(),
        lookalike.into(),
        administration,
        GRANT_REVOCATIONS_LINK,
        Vec::new(),
    )
    .await;
    refused(
        &linked,
        "a revocation link points at a revocation record",
        "a revocation link to a status shaped like a revocation",
    );

    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    assert_eq!(
        admin_grant_of(&conductors[0], alice, alice.agent_pubkey()).await,
        Some(alices_admin),
        "Alice's admin grant is still live"
    );
}

/// A removed administrator with a modified client: what the roster cannot
/// give her, and the limit that is stated and not closed.
///
/// Mallory was an administrator and Alice removed her. Her old admin grant is
/// still a valid record, as every grant is for ever, so validation accepts a
/// new grant resting on it: validation can prove a grant exists and cannot
/// prove that no revocation names it.
///
/// First, the roster. A roster link is valid when its tag carries an admin
/// grant its author wrote, and her fresh grant is one. Whether an agent
/// administers is asked of the grants (`can`), never of the roster, so the
/// link gives her nothing.
///
/// Second, the limit. When she also indexes the fresh grant under her own
/// key, `can` returns it: nobody has revoked *that* grant, and the reader
/// does not ask whether the grant beneath it was revoked first. Revocation is
/// a record of who was removed and when, not a wall against a modified
/// client (the spec, *Not closed here*). The assertion is here so the limit
/// is seen in a test, and so that closing it changes this line.
///
/// **To make it go red:** have `check_if_agent_is_administrator` read the
/// `AgentAdministrators` roster link again: the first question then answers
/// yes.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_administrator_with_a_modified_client() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;
    let administration = zome_index(&conductors[1], &mallory, "administration_integrity").await;
    let me = mallory.agent_pubkey().clone();

    let added: bool = conductors[0]
        .call(
            &alice.zome("administration"),
            "add_administrator",
            serde_json::json!({
                "entity": "network",
                "entity_original_action_hash": users[1],
                "agent_pubkeys": [me],
            }),
        )
        .await;
    assert!(added, "Alice makes Mallory an administrator");
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    let old_grant = admin_grant_of(&conductors[0], alice, &me)
        .await
        .expect("Mallory administers the network while her grant stands");

    let removed: bool = conductors[0]
        .call(
            &alice.zome("administration"),
            "remove_administrator",
            serde_json::json!({
                "entity": "network",
                "entity_original_action_hash": users[1],
                "agent_pubkeys": [me],
            }),
        )
        .await;
    assert!(removed, "Alice removes Mallory");
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    assert_eq!(
        admin_grant_of(&conductors[0], alice, &me).await,
        None,
        "a removed administrator's grant is revoked"
    );

    // Validation accepts the write: the old grant is a valid record, held by
    // the author, and an admin may grant admin.
    let fresh = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "admin".to_string(),
            holder: me.clone(),
            scope: None,
            authority: Authority::Grant(old_grant),
        },
    )
    .await
    .expect("validation cannot see the revocation, so the grant is written");

    // The roster link: valid, because its tag carries an admin grant written
    // by the link's author.
    forge_link(
        &conductors[1],
        &mallory,
        me.clone().into(),
        fresh.clone().into(),
        administration,
        AGENT_ADMINISTRATORS_LINK,
        fresh.get_raw_39().to_vec(),
    )
    .await
    .expect("the roster link carries a valid admin grant written by its author");
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    let still_admin: bool = conductors[0]
        .call(
            &alice.zome("administration"),
            "check_if_agent_is_administrator",
            serde_json::json!({ "entity": "network", "agent_pubkey": me }),
        )
        .await;
    assert!(
        !still_admin,
        "a forged roster link does not make a removed administrator one again"
    );

    // The stated limit: indexed under her key, the fresh grant is returned.
    forge_link(
        &conductors[1],
        &mallory,
        me.clone().into(),
        fresh.clone().into(),
        administration,
        AGENT_GRANTS_LINK,
        fresh.get_raw_39().to_vec(),
    )
    .await
    .expect("the index link carries a valid grant written by its author");
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    assert_eq!(
        admin_grant_of(&conductors[0], alice, &me).await,
        Some(fresh),
        "the stated limit: a grant resting on a revoked grant is valid, and `can` returns it"
    );
}

/// The links that index a grant are the granter's record of it: each create
/// rule, met by a forged link.
///
/// On a network with no key Mallory can write herself a root, so she has
/// grants of her own to mislink as well as Alice's to borrow. One row per
/// rule; each names the check that refuses it.
///
/// **To make it go red:** in `administration_integrity/src/grants.rs`, remove
/// the check a row names (`validate_grant_index_link` for the first four,
/// `grant_in_tag` and `validate_holder_role_link` for the roster rows): that
/// row's link is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_grant_index_link_is_the_granters_record_of_a_real_grant() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, false).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;
    let administration = zome_index(&conductors[1], &mallory, "administration_integrity").await;
    let me = mallory.agent_pubkey().clone();
    let alice_key = alice.agent_pubkey().clone();

    let alices_admin = admin_grant_of(&conductors[0], alice, &alice_key)
        .await
        .expect("Alice, who claimed the seat, administers the network");
    // Mallory's own grants: a root (no key, so it is accepted) and a member
    // grant resting on it.
    let my_root = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "admin".to_string(),
            holder: me.clone(),
            scope: None,
            authority: Authority::Progenitor { signature: Signature([0; 64]) },
        },
    )
    .await
    .expect("without a key Mallory's root is accepted");
    let my_member = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "member".to_string(),
            holder: me.clone(),
            scope: None,
            authority: Authority::Grant(my_root.clone()),
        },
    )
    .await
    .expect("a member grant resting on a held admin grant is valid");
    await_consistency_s(15, [alice, &mallory]).await.unwrap();

    let tag = |grant: &ActionHash| grant.get_raw_39().to_vec();
    let link = |base: AnyLinkableHash, target: AnyLinkableHash, link_type: u8, tag: Vec<u8>| {
        forge_link(&conductors[1], &mallory, base, target, administration, link_type, tag)
    };

    // AgentGrants and AllGrants.
    refused(
        &link(me.clone().into(), alices_admin.clone().into(), AGENT_GRANTS_LINK, tag(&alices_admin)).await,
        "an index link is written by the agent who wrote the grant",
        "indexing a grant somebody else wrote",
    );
    refused(
        &link(alice_key.clone().into(), my_root.clone().into(), AGENT_GRANTS_LINK, tag(&my_root)).await,
        "an agent's grant index holds that agent's grants",
        "indexing a grant from a key that does not hold it",
    );
    refused(
        &link(me.clone().into(), my_member.clone().into(), AGENT_GRANTS_LINK, tag(&my_root)).await,
        "a grant index link points at the grant its tag carries",
        "an index link whose target is not the grant in its tag",
    );
    refused(
        &link(me.clone().into(), my_root.clone().into(), ALL_GRANTS_LINK, vec![1, 2, 3]).await,
        "the link's tag does not carry a grant",
        "an index link whose tag is not a grant",
    );

    // The administrator roster.
    refused(
        &link(me.clone().into(), users[1].clone().into(), AGENT_ADMINISTRATORS_LINK, tag(&my_member)).await,
        "and the tag carries a member grant",
        "a roster link carrying a member grant",
    );
    refused(
        &link(alice_key.into(), users[0].clone().into(), AGENT_ADMINISTRATORS_LINK, tag(&my_root)).await,
        "index link starts at the grant's holder",
        "a roster link from a key that does not hold the grant",
    );
}

/// The network is never left with no administrator, counted from the grants.
///
/// `revoke_role` is a public call and ends a role without touching the roster
/// links, so after it the roster still lists two administrators where the
/// grants say one. The guard used to count roster links, and so let the one
/// administrator who was left be removed (found on the home server run of
/// 12 November). Both doors are tried: `remove_administrator`, and
/// `revoke_role` on the last live admin grant.
///
/// **To make this go red:** drop the guard from `revoke_role`: the second
/// door opens and the last grant is revoked. The removal assertion needs both
/// guards gone, because `remove_administrator` asks the same rule first,
/// before anything is written, and then revokes through `revoke_role`.
#[tokio::test(flavor = "multi_thread")]
async fn the_last_administrator_is_counted_from_the_grants() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;
    let her = mallory.agent_pubkey().clone();
    let me = alice.agent_pubkey().clone();

    let added: bool = conductors[0]
        .call(
            &alice.zome("administration"),
            "add_administrator",
            serde_json::json!({
                "entity": "network",
                "entity_original_action_hash": users[1],
                "agent_pubkeys": [her],
            }),
        )
        .await;
    assert!(added, "Alice makes Mallory an administrator");
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    let her_grant = admin_grant_of(&conductors[0], alice, &her)
        .await
        .expect("Mallory administers the network while her grant stands");
    let my_grant = admin_grant_of(&conductors[0], alice, &me)
        .await
        .expect("Alice administers the network");

    // The honest revocation, by the public call: the roster is not touched.
    let _: ActionHash = conductors[0]
        .call(
            &alice.zome("administration"),
            "revoke_role",
            serde_json::json!({ "grant": her_grant, "reason": "testing the last-administrator count" }),
        )
        .await;
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    assert_eq!(
        admin_grant_of(&conductors[0], alice, &her).await,
        None,
        "Mallory no longer administers"
    );

    let removal = reason(
        conductors[0]
            .call_fallible::<_, bool>(
                &alice.zome("administration"),
                "remove_administrator",
                serde_json::json!({
                    "entity": "network",
                    "entity_original_action_hash": users[0],
                    "agent_pubkeys": [me],
                }),
            )
            .await,
    );
    match &removal {
        Ok(_) => panic!("removing the only administrator with a live grant should be refused"),
        Err(text) => assert!(
            text.contains("Cannot remove last admin"),
            "the removal should be refused as the last administrator; got {text}"
        ),
    }

    let revocation = reason(
        conductors[0]
            .call_fallible::<_, ActionHash>(
                &alice.zome("administration"),
                "revoke_role",
                serde_json::json!({ "grant": my_grant, "reason": "testing the other door" }),
            )
            .await,
    );
    refused(
        &revocation,
        "Cannot remove last admin",
        "revoking the last live admin grant",
    );

    assert!(
        admin_grant_of(&conductors[0], alice, &me).await.is_some(),
        "Alice still administers the network after both refusals"
    );
}

/// Makes Mallory an administrator, by Alice, and returns Mallory's admin grant.
async fn made_administrator(
    conductors: &SweetConductorBatch,
    alice: &SweetCell,
    mallory: &SweetCell,
    mallory_user: &ActionHash,
) -> ActionHash {
    let her = mallory.agent_pubkey().clone();
    let added: bool = conductors[0]
        .call(
            &alice.zome("administration"),
            "add_administrator",
            serde_json::json!({
                "entity": "network",
                "entity_original_action_hash": mallory_user,
                "agent_pubkeys": [her],
            }),
        )
        .await;
    assert!(added, "Alice makes Mallory an administrator");
    await_consistency_s(15, [alice, mallory]).await.unwrap();
    admin_grant_of(&conductors[0], alice, &her)
        .await
        .expect("Mallory administers the network while her grant stands")
}

/// The rules for who may write a grant, each met by a forged grant.
///
/// Mallory is an accepted member and nothing more. Four grants, one per rule
/// in `validate_role_grant`: an admin grant resting on Alice's admin grant
/// (borrowed authority), one resting on her own member grant (a member grants
/// nothing), an admin grant with a scope, and a member grant that claims the
/// progenitor's signature. Then the honest question: she administers nothing.
///
/// **To make it go red:** in `administration_integrity/src/grants.rs`, remove
/// the check a row names: that row is no longer refused for the reason it
/// names (the first two grants are then written; the last two meet the next
/// check and are refused with a different message).
#[tokio::test(flavor = "multi_thread")]
async fn a_grant_is_refused_when_its_author_has_no_authority_for_it() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;
    let administration = zome_index(&conductors[1], &mallory, "administration_integrity").await;
    let me = mallory.agent_pubkey().clone();

    let alices_grant = admin_grant_of(&conductors[0], alice, alice.agent_pubkey())
        .await
        .expect("Alice, the progenitor, administers the network");
    let my_member_grant = grants_of(&conductors[1], &mallory, &me)
        .await
        .into_iter()
        .find(|(_, grant)| grant.role == "member")
        .map(|(hash, _)| hash)
        .expect("an accepted member holds a member grant");

    let admin_resting_on = |authority: Authority, scope: Option<ActionHash>, role: &str| RoleGrant {
        role: role.to_string(),
        holder: me.clone(),
        scope,
        authority,
    };

    let borrowed = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        admin_resting_on(Authority::Grant(alices_grant.clone()), None, "admin"),
    )
    .await;
    refused(
        &borrowed,
        "a grant is written by the holder of the grant it rests on",
        "an admin grant resting on somebody else's grant",
    );

    let from_a_member = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        admin_resting_on(Authority::Grant(my_member_grant), None, "admin"),
    )
    .await;
    refused(
        &from_a_member,
        "a member may not grant admin here",
        "an admin grant resting on a member grant",
    );

    let scoped = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        admin_resting_on(Authority::Grant(alices_grant), Some(users[1].clone()), "admin"),
    )
    .await;
    refused(&scoped, "does not take a scope", "an admin grant with a scope");

    let root_for_a_member = forge_entry(
        &conductors[1],
        &mallory,
        administration,
        ROLE_GRANT,
        admin_resting_on(
            Authority::Progenitor {
                signature: Signature([0u8; 64]),
            },
            None,
            "member",
        ),
    )
    .await;
    refused(
        &root_for_a_member,
        "the progenitor key grants the first administrators, nothing else",
        "a member grant claiming the progenitor's signature",
    );

    assert_eq!(
        admin_grant_of(&conductors[0], alice, &me).await,
        None,
        "after four refusals Mallory administers nothing"
    );
}

/// An administrator whose roster link is gone can still be removed.
///
/// The roster is an index for listing administrators, and anyone can
/// tombstone a roster link (no rule refuses it yet). `remove_administrator`
/// used to fail when it could not find the link, so one forged tombstone made
/// an administrator impossible to remove. Mallory tombstones her own.
///
/// **To make it go red:** have `remove_administrator` return an error when the
/// entity's `AllAdministrators` link is not found.
#[tokio::test(flavor = "multi_thread")]
async fn an_administrator_whose_roster_link_is_gone_can_still_be_removed() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;
    let me = mallory.agent_pubkey().clone();
    made_administrator(&conductors, alice, &mallory, &users[1]).await;

    let roster: Vec<Link> = conductors[1]
        .call(
            &mallory.zome("administration"),
            "get_all_administrators_links",
            "network".to_string(),
        )
        .await;
    let mine = roster
        .into_iter()
        .find(|link| link.target == users[1].clone().into())
        .expect("Mallory's entity is on the roster");
    forge_delete_link(&conductors[1], &mallory, mine.create_link_hash)
        .await
        .expect("no rule refuses a tombstone on a roster link yet");
    await_consistency_s(15, [alice, &mallory]).await.unwrap();

    let removed: bool = conductors[0]
        .call(
            &alice.zome("administration"),
            "remove_administrator",
            serde_json::json!({
                "entity": "network",
                "entity_original_action_hash": users[1],
                "agent_pubkeys": [me],
            }),
        )
        .await;
    assert!(removed, "Alice removes Mallory though her roster link is gone");
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    assert_eq!(
        admin_grant_of(&conductors[0], alice, &me).await,
        None,
        "and the removal took her grant"
    );
}

/// An administrator revoked by `revoke_role` can be made one again.
///
/// `revoke_role` ends the role and leaves the roster link, so the roster
/// still lists the entity. `add_administrator` used to return early on the
/// roster's word and write nothing, leaving a listed administrator with no
/// grant and no way to give them one through the app.
///
/// **To make it go red:** have `add_administrator` return `true` when
/// `check_if_entity_is_administrator` says the entity is listed.
#[tokio::test(flavor = "multi_thread")]
async fn an_administrator_revoked_by_revoke_role_can_be_added_again() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;
    let her = mallory.agent_pubkey().clone();
    let first_grant = made_administrator(&conductors, alice, &mallory, &users[1]).await;

    let _: ActionHash = conductors[0]
        .call(
            &alice.zome("administration"),
            "revoke_role",
            serde_json::json!({ "grant": first_grant, "reason": "testing a second appointment" }),
        )
        .await;
    await_consistency_s(15, [alice, &mallory]).await.unwrap();
    assert_eq!(
        admin_grant_of(&conductors[0], alice, &her).await,
        None,
        "revoked, Mallory administers nothing"
    );

    let second_grant = made_administrator(&conductors, alice, &mallory, &users[1]).await;
    assert_ne!(
        second_grant, first_grant,
        "the second appointment is a new grant, not the revoked one"
    );
}

/// With the roster emptied by a forged tombstone, a new user still registers,
/// and does not become an administrator.
///
/// No progenitor key. Alice claims the first administrator seat. Mallory
/// tombstones Alice's roster link, which no rule refuses yet. `create_user`
/// once offered the root to the first user and decided "first" by the roster:
/// read that way, Bob would have been made an administrator, or `create_user`
/// would have failed for him and everyone after him. Since #600 `create_user`
/// asks nothing on a keyless network, and Bob must still register as a plain
/// member.
///
/// **To make it go red:** have `create_user` register the first user again and
/// decide "first" from `get_all_administrators_links`: Bob's registration fails.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_user_registers_when_the_roster_has_been_emptied() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, false).await;
    let (alice, bob) = (&cells[0], &cells[1]);

    // One at a time: Alice takes the seat with the claim, Mallory only registers.
    for (i, cell, name) in [(0usize, alice, "Alice"), (2, &mallory, "Mallory")] {
        conductors[i]
            .call::<_, Record>(&cell.zome("users_organizations"), "create_user", sample_user(name))
            .await;
        if i == 0 {
            claim_first_administrator_if_open(&conductors[0], cell).await;
        }
        await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    }
    assert!(
        admin_grant_of(&conductors[0], alice, alice.agent_pubkey()).await.is_some(),
        "Alice, who claimed the seat, administers the network"
    );

    let roster: Vec<Link> = conductors[2]
        .call(
            &mallory.zome("administration"),
            "get_all_administrators_links",
            "network".to_string(),
        )
        .await;
    assert!(!roster.is_empty(), "the roster lists Alice before the tombstone");
    for link in roster {
        forge_delete_link(&conductors[2], &mallory, link.create_link_hash)
            .await
            .expect("no rule refuses a tombstone on a roster link yet");
    }
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    let registered = reason(
        conductors[1]
            .call_fallible::<_, Record>(
                &bob.zome("users_organizations"),
                "create_user",
                sample_user("Bob"),
            )
            .await,
    );
    assert!(
        registered.is_ok(),
        "Bob registers though the roster reads empty; got {registered:?}"
    );
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();
    assert_eq!(
        admin_grant_of(&conductors[0], alice, bob.agent_pubkey()).await,
        None,
        "and is not made an administrator: Alice still holds a live grant"
    );
    assert!(
        admin_grant_of(&conductors[0], alice, alice.agent_pubkey()).await.is_some(),
        "Alice still administers"
    );
}

/// An administrator who removes the one who appointed them still stands.
///
/// Mallory's grant rests on Alice's. Removing Alice revokes Alice's grant,
/// not Mallory's: what a holder gave while they held a role stands when they
/// lose it (removing a role never undoes past acts). Through the honest
/// calls, on Mallory's own conductor.
///
/// **To make it go red:** have `live_grants_of` leave out any grant whose
/// authority has been revoked: Mallory then holds nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_administrator_who_removes_their_appointer_still_stands() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(1, true).await;
    let alice = &cells[0];
    let users = everyone_accepted(&conductors, &[alice, &mallory]).await;
    let me = mallory.agent_pubkey().clone();
    made_administrator(&conductors, alice, &mallory, &users[1]).await;

    let removed: bool = conductors[1]
        .call(
            &mallory.zome("administration"),
            "remove_administrator",
            serde_json::json!({
                "entity": "network",
                "entity_original_action_hash": users[0],
                "agent_pubkeys": [alice.agent_pubkey()],
            }),
        )
        .await;
    assert!(removed, "Mallory removes Alice, who appointed her");
    await_consistency_s(15, [alice, &mallory]).await.unwrap();

    for (i, cell, where_asked) in [(0usize, alice, "Alice's"), (1, &mallory, "Mallory's")] {
        assert!(
            admin_grant_of(&conductors[i], cell, &me).await.is_some(),
            "Mallory still administers, asked on {where_asked} conductor"
        );
        assert_eq!(
            admin_grant_of(&conductors[i], cell, alice.agent_pubkey()).await,
            None,
            "Alice no longer does, asked on {where_asked} conductor"
        );
    }
}

/// An administrator removes several keys in one call, their own among them.
///
/// Alice appoints Bob and Mallory, then removes herself and Mallory together,
/// her own key listed first. Each revocation rests on the caller's own grant,
/// so her own key has to go last or she could not revoke the other. Bob is
/// left administering. An empty list of keys is refused first: it would pass
/// the last-administrator rule and tidy a roster link while removing nobody.
///
/// **To make it go red:** have `remove_administrator` revoke the keys in the
/// order given: revoking Mallory then fails as `Unauthorized`.
#[tokio::test(flavor = "multi_thread")]
async fn several_keys_are_removed_in_one_call_the_callers_own_last() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let me = alice.agent_pubkey().clone();
    for (user, cell) in [(&users[1], bob), (&users[2], &mallory)] {
        let added: bool = conductors[0]
            .call(
                &alice.zome("administration"),
                "add_administrator",
                serde_json::json!({
                    "entity": "network",
                    "entity_original_action_hash": user,
                    "agent_pubkeys": [cell.agent_pubkey()],
                }),
            )
            .await;
        assert!(added, "Alice appoints a second and a third administrator");
    }
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    let nobody = reason(
        conductors[0]
            .call_fallible::<_, bool>(
                &alice.zome("administration"),
                "remove_administrator",
                serde_json::json!({
                    "entity": "network",
                    "entity_original_action_hash": users[0],
                    "agent_pubkeys": [],
                }),
            )
            .await,
    );
    match &nobody {
        Ok(_) => panic!("a removal that names no key should be refused"),
        Err(text) => assert!(
            text.contains("an administrator needs an agent key"),
            "a removal that names no key should say so; got {text}"
        ),
    }

    let removed: bool = conductors[0]
        .call(
            &alice.zome("administration"),
            "remove_administrator",
            serde_json::json!({
                "entity": "network",
                "entity_original_action_hash": users[0],
                "agent_pubkeys": [me, mallory.agent_pubkey()],
            }),
        )
        .await;
    assert!(removed, "Alice removes herself and Mallory in one call");
    await_consistency_s(15, [alice, bob, &mallory]).await.unwrap();

    assert_eq!(admin_grant_of(&conductors[1], bob, &me).await, None);
    assert_eq!(
        admin_grant_of(&conductors[1], bob, mallory.agent_pubkey()).await,
        None
    );
    assert!(
        admin_grant_of(&conductors[1], bob, bob.agent_pubkey()).await.is_some(),
        "Bob is left administering the network"
    );
}

/// An `Inbox` link is its author's record of their own message, through
/// `validate` and not only as pure functions.
///
/// Three of the link rules of `messaging_integrity` (the tag, the author
/// match, who may delete) are unit-tested as `check_*` functions; the other
/// two (the base is an agent key, the target is a message) are inline in
/// `validate`. This drives all five through the network with a forged link,
/// so a rule computed in `validate` and not returned would show. Everyone is
/// an accepted member, so the grant rule is not what refuses anything here.
///
/// **To make it go red:** in `messaging_integrity/src/lib.rs`, the `Inbox`
/// arms of `validate`, return `Valid` before the check a row names: that
/// row's link, or the tombstone, is written.
#[tokio::test(flavor = "multi_thread")]
async fn an_inbox_link_is_its_authors_record_of_their_own_message() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let messaging = zome_index(&conductors[2], &mallory, "messaging_integrity").await;
    let me = mallory.agent_pubkey().clone();
    let alice_key = alice.agent_pubkey().clone();

    // Bob writes to Alice, and Mallory to Bob, through the app.
    let from_bob: Vec<SentMessage> = conductors[1]
        .call(
            &bob.zome("messaging"),
            "send_message",
            SendMessageInput {
                to_user: users[0].clone(),
                content: "for Alice only".to_string(),
            },
        )
        .await;
    let from_mallory: Vec<SentMessage> = conductors[2]
        .call(
            &mallory.zome("messaging"),
            "send_message",
            SendMessageInput {
                to_user: users[1].clone(),
                content: "hello Bob".to_string(),
            },
        )
        .await;
    await_consistency_s(30, [alice, bob, &mallory]).await.unwrap();
    let bobs_message = from_bob
        .iter()
        .find(|sent| sent.agent == alice_key)
        .expect("Bob's message has a copy for Alice")
        .hash
        .clone();
    let mallorys_message = from_mallory[0].hash.clone();

    let link = |base: AnyLinkableHash, target: AnyLinkableHash, tag: Vec<u8>| {
        forge_link(&conductors[2], &mallory, base, target, messaging, INBOX_LINK, tag)
    };

    // An interloper cannot link somebody else's message into an inbox.
    refused(
        &link(me.clone().into(), bobs_message.clone().into(), Vec::new()).await,
        "must be authored by the author of the message it points to",
        "linking Bob's message into another inbox",
    );
    // Her own message, but a tag that could carry a label.
    refused(
        &link(alice_key.clone().into(), mallorys_message.clone().into(), vec![1]).await,
        "tag must be empty",
        "an Inbox link with a tag",
    );
    // Her own message, hung from something that is not anybody's inbox.
    refused(
        &link(users[0].clone().into(), mallorys_message.into(), Vec::new()).await,
        "An Inbox link's base must be an agent key",
        "an Inbox link whose base is a User record",
    );
    // A target that is not a message at all.
    refused(
        &link(alice_key.clone().into(), users[0].clone().into(), Vec::new()).await,
        "target must be an EncryptedMessage",
        "an Inbox link to a User record",
    );

    // And nobody but its author takes a link out of an inbox.
    let inbox = links_of(&conductors[2], &mallory, alice_key.into(), messaging, INBOX_LINK).await;
    let bobs_link = inbox
        .iter()
        .find(|l| l.target == bobs_message.clone().into())
        .expect("Bob's Inbox link to Alice is held by Mallory's node")
        .create_link_hash
        .clone();
    let removed = forge_delete_link(&conductors[2], &mallory, bobs_link).await;
    refused(
        &removed,
        "Only the author of an Inbox link may delete it",
        "tombstoning Bob's Inbox link",
    );
}

/// An accepted member with no member grant is told so, and nothing is written.
///
/// Acceptance writes the grant and the accepted link together, so the usual way
/// to be accepted without a grant is propagation: one reached this node before
/// the other. The same state is reached here without a race: Alice revokes
/// Bob's member grant with `revoke_role` and leaves his status accepted. His
/// send is then refused by the app with the error that names the grant, before
/// anything is encrypted or committed, and he has sent nothing.
///
/// **To make it go red:** in `deliver`, attach `None` when `can_i` finds no
/// grant instead of returning `NoMemberGrantYet`: the send then fails on the
/// validation reason ("Sending a message is a member act: ..."), not on this one.
#[tokio::test(flavor = "multi_thread")]
async fn an_accepted_member_with_no_grant_is_told_so_and_sends_nothing() {
    let (conductors, cells, mallory) = setup_agents_and_a_forger(2, true).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let users = everyone_accepted(&conductors, &[alice, bob, &mallory]).await;
    let bobs_member_grant = grants_of(&conductors[0], alice, bob.agent_pubkey())
        .await
        .into_iter()
        .find(|(_, grant)| grant.role == "member")
        .map(|(hash, _)| hash)
        .expect("an accepted member holds a member grant");

    let _: ActionHash = conductors[0]
        .call(
            &alice.zome("administration"),
            "revoke_role",
            serde_json::json!({ "grant": bobs_member_grant, "reason": "testing a send with no grant" }),
        )
        .await;
    await_consistency_s(30, [alice, bob, &mallory]).await.unwrap();

    let sent = reason(
        conductors[1]
            .call_fallible::<_, Vec<SentMessage>>(
                &bob.zome("messaging"),
                "send_message",
                SendMessageInput {
                    to_user: users[0].clone(),
                    content: "can you hear me".to_string(),
                },
            )
            .await,
    );
    match &sent {
        Ok(copies) => panic!("a member with no grant should not send; wrote {copies:?}"),
        Err(text) => assert!(
            text.contains("no member grant yet"),
            "the refusal should name the missing grant; got {text}"
        ),
    }

    let bobs_sent: Vec<serde_json::Value> = conductors[1]
        .call(&bob.zome("messaging"), "get_sent", ())
        .await;
    assert!(
        bobs_sent.is_empty(),
        "nothing was written by the refused send; got {bobs_sent:?}"
    );
}

// ── Spike for #616: a network founded by a quorum of keys ───────────────────

/// `cell` takes the seat `list` offers it, through the coordinator.
async fn take_seat(
    conductor: &SweetConductor,
    cell: &SweetCell,
    list: &ActionHash,
) -> Result<ActionHash, String> {
    reason(
        conductor
            .call_fallible(&cell.zome("administration"), "take_seat", list.clone())
            .await,
    )
}

/// Mallory writes an admin seat for `holder` citing `list`.
async fn forge_seat(
    conductors: &SweetConductorBatch,
    mallory: &SweetCell,
    holder: &AgentPubKey,
    list: &ActionHash,
) -> Result<ActionHash, String> {
    let at = conductors.len() - 1;
    let administration = zome_index(&conductors[at], mallory, "administration_integrity").await;
    forge_entry(
        &conductors[at],
        mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "admin".to_string(),
            holder: holder.clone(),
            scope: None,
            authority: Authority::List(list.clone()),
        },
    )
    .await
}

/// Mallory indexes one of her grants under her key, as `write_grant` would, so
/// honest nodes find it when they ask what she holds.
async fn index_under_mallory(conductors: &SweetConductorBatch, mallory: &SweetCell, grant: &ActionHash) {
    let at = conductors.len() - 1;
    let administration = zome_index(&conductors[at], mallory, "administration_integrity").await;
    forge_link(
        &conductors[at],
        mallory,
        mallory.agent_pubkey().clone().into(),
        grant.clone().into(),
        administration,
        AGENT_GRANTS_LINK,
        grant.get_raw_39().to_vec(),
    )
    .await
    .expect("the index link carries a valid grant written by its author");
}

/// The founders' list 0 naming `members`, signed by the first two founding keys
/// (held in `keys`) and written by `cell`.
async fn founders_list_0(
    keys: &SweetConductor,
    founding: &[AgentPubKey],
    conductor: &SweetConductor,
    cell: &SweetCell,
    members: Vec<AgentPubKey>,
) -> ActionHash {
    let dna = cell.cell_id().dna_hash().clone();
    let list = admin_list(
        &[(keys, &founding[0]), (keys, &founding[1])],
        &dna,
        0,
        members,
        vec![],
        None,
    )
    .await;
    publish_list(conductor, cell, list)
        .await
        .expect("the founders' list 0 is written")
}

/// Two of three founding keys sign list 0, naming Alice, and she takes her
/// seat. One key seats nobody, however it is dressed, and the single-key root
/// is closed. Mallory works from a fresh install, a history of her own, as an
/// attacker with a leaked key would: who may be seated rests on signatures and
/// the DNA's properties, which no history of hers changes. A seat is written by
/// the agent it seats, on a list that names them.
///
/// **To make it go red:** in `zomes/integrity/administration/src/grants.rs`,
/// make `by_founders_enough` in `validate_admin_list` always `true`: case 1 is
/// then written. Or take out the `SeatNotOnList` check in `validate_role_grant`:
/// case 6 is written. Or take out the `ListSeatsItsRoleOnly` check: case 10 is
/// refused for the wrong reason ("names its holder").
#[tokio::test(flavor = "multi_thread")]
async fn a_quorum_of_founding_keys_signs_list_0_and_one_key_seats_nobody() {
    let (conductors, cells, mallory, founding) = setup_a_founded_network(1, 3, 2).await;
    let alice = &cells[0];
    let at = conductors.len() - 1;
    let keys = &conductors[0];
    let dna = alice.cell_id().dna_hash().clone();
    let (a, me) = (alice.agent_pubkey().clone(), mallory.agent_pubkey().clone());

    // Two of three founding keys sign list 0, naming Alice; she takes her seat.
    let list0 = admin_list(
        &[(keys, &founding[0]), (keys, &founding[2])],
        &dna,
        0,
        vec![a.clone()],
        vec![],
        None,
    )
    .await;
    let signatures = list0.signatures.clone();
    let list0 = publish_list(&conductors[0], alice, list0)
        .await
        .expect("two of three founding keys sign list 0");
    await_consistency_s(30, [alice, &mallory]).await.unwrap();
    let seat = take_seat(&conductors[0], alice, &list0).await;
    assert!(seat.is_ok(), "Alice takes the seat list 0 offers her; got {seat:?}");
    await_consistency_s(30, [alice, &mallory]).await.unwrap();
    assert!(
        admin_grant_of(&conductors[at], &mallory, &a).await.is_some(),
        "every node reads Alice as an administrator"
    );

    // 1. One leaked founding key signs a list 0 naming Mallory.
    let one = admin_list(&[(keys, &founding[0])], &dna, 0, vec![me.clone()], vec![], None).await;
    refused(
        &publish_list(&conductors[at], &mallory, one).await,
        "below its quorum: 1 valid, 2 needed",
        "one founding key",
    );

    // 2. The same key twice.
    let mut twice = admin_list(&[(keys, &founding[0])], &dna, 0, vec![me.clone()], vec![], None).await;
    let again = twice.signatures[0].clone();
    twice.signatures.push(again);
    refused(
        &publish_list(&conductors[at], &mallory, twice).await,
        "in key order, each key once",
        "one founding key counted twice",
    );

    // 3. The leaked key and a key of her own.
    let own_key = SweetAgents::one(conductors[at].keystore()).await;
    let padded = admin_list(
        &[(keys, &founding[0]), (&conductors[at], &own_key)],
        &dna,
        0,
        vec![me.clone()],
        vec![],
        None,
    )
    .await;
    refused(
        &publish_list(&conductors[at], &mallory, padded).await,
        "below its quorum: 1 valid",
        "a founding key and a key of her own",
    );

    // 4. The founders' real signatures on Alice's list 0, carried over to one naming Mallory.
    let mut carried = admin_list(&[], &dna, 0, vec![me.clone()], vec![], None).await;
    carried.signatures = signatures;
    refused(
        &publish_list(&conductors[at], &mallory, carried).await,
        "below its quorum: 0 valid",
        "the founders' signatures on a list naming Mallory",
    );

    // 5. Two founders' real signatures, made for another network: a rehearsal with the same keys.
    let rehearsal = DnaHash::from_raw_32(vec![7; 32]);
    let elsewhere = admin_list(
        &[(keys, &founding[0]), (keys, &founding[1])],
        &rehearsal,
        0,
        vec![me.clone()],
        vec![],
        None,
    )
    .await;
    refused(
        &publish_list(&conductors[at], &mallory, elsewhere).await,
        "below its quorum: 0 valid",
        "two founders' signatures made for another network",
    );

    // 6. A seat on Alice's list 0, which does not name Mallory.
    refused(
        &forge_seat(&conductors, &mallory, &me, &list0).await,
        "names its holder",
        "a seat on a list that does not name her",
    );

    // 7. Alice's seat, written by Mallory.
    refused(
        &forge_seat(&conductors, &mallory, &a, &list0).await,
        "written by the agent it seats",
        "Alice's seat written by Mallory",
    );

    // 8. The single-key root, with a founding key's real signature.
    let body = GrantBody {
        role: "admin".to_string(),
        holder: me.clone(),
        scope: None,
    };
    let bytes = holochain_serialized_bytes::encode(&body).expect("the body serialises");
    let leaked = keys
        .keystore()
        .sign(founding[0].clone(), bytes.into())
        .await
        .expect("the founding key signs");
    let administration = zome_index(&conductors[at], &mallory, "administration_integrity").await;
    let single = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "admin".to_string(),
            holder: me.clone(),
            scope: None,
            authority: Authority::Progenitor { signature: leaked },
        },
    )
    .await;
    refused(&single, "founded by a quorum of keys, not by one", "a single-key root");

    // 9. A list whose scope is not an organisation's claim: here, Alice's list 0.
    let mut scoped = admin_list(
        &[(keys, &founding[0]), (keys, &founding[1])],
        &dna,
        0,
        vec![me.clone()],
        vec![],
        None,
    )
    .await;
    scoped.scope = Some(list0.clone());
    refused(
        &publish_list(&conductors[at], &mallory, scoped).await,
        "scope is an organisation's claim",
        "a list scoped to something that is not an organisation",
    );

    // 10. A seat claiming a role the list does not seat: a member grant citing list 0.
    let member_seat = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "member".to_string(),
            holder: me.clone(),
            scope: None,
            authority: Authority::List(list0.clone()),
        },
    )
    .await;
    refused(&member_seat, "seats only the role its scope is for", "a member grant citing an admin list");

    assert!(
        admin_grant_of(&conductors[0], alice, &me).await.is_none(),
        "Mallory administers nothing"
    );
}

/// A seat counts while it rests on a list on the line this network follows and
/// the latest list names its holder. Nobody else seats anyone.
///
/// The founders' list 0 names Alice and Bob, who take their seats. Alice cannot
/// make Mallory an administrator by a grant, and Mallory cannot take a seat
/// list 0 does not offer her. The founders' list 1 names Alice, Bob and Mallory.
/// A rival list 1, signed by Alice and Bob (a majority of list 0), names Bob
/// and Mallory: the founders signed the other, so the rival is never read.
/// Mallory's seat on the rival, written with her modified client, is valid and
/// counts for nothing, though the latest list names her; so does a member
/// grant she writes herself resting on it. Her seat on the founders' list 1
/// counts. The founders' list 2 then drops her, with a cut-off, and she holds
/// no seat; a fresh seat on list 1, which still names her, is valid and counts
/// for nothing either. Last, holding an old seat, she writes herself an admin
/// grant on it: refused.
///
/// **To make it go red:** in `zomes/coordinator/administration/src/grants.rs`,
/// make `cites_the_line` return `Ok(true)` at the top: her seat on the rival
/// counts. Or make `named_but_unseated` return no one: Mallory is not listed
/// before she takes her seat. Or take `cites_the_line` out of `stands_on_its_authority`: the
/// member grant resting on the rival seat lets her participate. Or make
/// `seat_allowed_in` return `true` once the chain is sound: after list 2 drops
/// her she still holds a seat. Or, in `zomes/integrity/administration/src/grants.rs`,
/// take out the `AdminSeatedByList` check under `Authority::Grant`: her admin
/// grant on her old seat is written. (Alice's grant is refused by the app
/// before validation sees it.)
#[tokio::test(flavor = "multi_thread")]
async fn a_seat_rests_on_a_list_on_the_line_that_names_its_holder() {
    let (conductors, cells, mallory, founding) = setup_a_founded_network(2, 3, 2).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let at = conductors.len() - 1;
    let keys = &conductors[0];
    let dna = alice.cell_id().dna_hash().clone();
    let (a, b, m) = (
        alice.agent_pubkey().clone(),
        bob.agent_pubkey().clone(),
        mallory.agent_pubkey().clone(),
    );
    let founders = [(keys, &founding[0]), (keys, &founding[1])];

    let list0 = founders_list_0(keys, &founding, &conductors[0], alice, vec![a.clone(), b.clone()]).await;
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    for (conductor, cell) in [(&conductors[0], alice), (&conductors[1], bob)] {
        let seat = take_seat(conductor, cell, &list0).await;
        assert!(seat.is_ok(), "each takes the seat list 0 offers; got {seat:?}");
    }
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();

    // Nobody is seated by an administrator's grant, nor on a list that does not name them.
    let by_grant: Result<ActionHash, String> = reason(
        conductors[0]
            .call_fallible(
                &alice.zome("administration"),
                "grant_role",
                serde_json::json!({ "role": "Admin", "holder": m, "scope": null }),
            )
            .await,
    );
    refused(&by_grant, "seated by an admin list, not by a grant", "Alice granting Mallory a seat");
    refused(
        &take_seat(&conductors[at], &mallory, &list0).await,
        "does not name you",
        "Mallory taking a seat list 0 does not offer",
    );

    // The founders' list 1 names Mallory too. A rival list 1, signed by Alice and Bob,
    // names Bob and Mallory and drops Alice.
    let list1 = admin_list(
        &founders,
        &dna,
        1,
        vec![a.clone(), b.clone(), m.clone()],
        vec![],
        Some(list0.clone()),
    )
    .await;
    let list1 = publish_list(&conductors[1], bob, list1)
        .await
        .expect("the founders' list 1");
    let alices_cut: CutOff = conductors[1]
        .call::<_, Option<CutOff>>(&bob.zome("administration"), "cut_off_for", a.clone())
        .await
        .expect("Bob sees how far Alice's chain has reached");
    let rival = admin_list(
        &[(&conductors[0], &a), (&conductors[1], &b)],
        &dna,
        1,
        vec![b.clone(), m.clone()],
        vec![alices_cut],
        Some(list0.clone()),
    )
    .await;
    let rival = publish_list(&conductors[0], alice, rival)
        .await
        .expect("a majority of list 0 may sign a list 1");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(
        matches!(latest(&conductors[0], alice).await, LatestAdminList::One { list, .. } if list.members == vec![a.clone(), b.clone(), m.clone()]),
        "the founders' list 1 is followed, and the rival is not read"
    );
    assert_eq!(
        unseated(&conductors[0], alice).await,
        vec![(m.clone(), Unseated::NeverTookSeat)],
        "Mallory is named on list 1 and has not taken her seat"
    );

    // Mallory's seat on the rival, which names her but is not on the line.
    let off_line = forge_seat(&conductors, &mallory, &m, &rival)
        .await
        .expect("validation accepts a seat on a list that names her");
    index_under_mallory(&conductors, &mallory, &off_line).await;
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(
        !seated(&conductors[0], alice, &m).await,
        "a seat on a list nobody follows counts for nothing, though the latest list names her"
    );
    assert_eq!(
        unseated(&conductors[0], alice).await,
        vec![(m.clone(), Unseated::NeverTookSeat)],
        "her seat on the rival does not count as taking the seat list 1 offers"
    );

    // A member grant she writes herself, resting on that seat.
    let administration = zome_index(&conductors[at], &mallory, "administration_integrity").await;
    let resting = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "member".to_string(),
            holder: m.clone(),
            scope: None,
            authority: Authority::Grant(off_line.clone()),
        },
    )
    .await
    .expect("validation accepts a member grant resting on a valid seat");
    index_under_mallory(&conductors, &mallory, &resting).await;
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    let participates: Option<ActionHash> = conductors[0]
        .call(
            &alice.zome("administration"),
            "can",
            serde_json::json!({ "agent": m, "ability": "Participate", "scope": null }),
        )
        .await;
    assert_eq!(
        participates, None,
        "a grant resting on a seat off the line does not stand"
    );

    // Her seat on the founders' list 1 counts.
    let on_line = take_seat(&conductors[at], &mallory, &list1)
        .await
        .expect("Mallory takes the seat list 1 offers her");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(seated(&conductors[0], alice, &m).await, "on list 1, Mallory holds a seat");
    assert!(
        unseated(&conductors[0], alice).await.is_empty(),
        "everyone list 1 names now holds a seat"
    );

    // The founders' list 2 drops her, with a cut-off.
    let cut: CutOff = conductors[0]
        .call::<_, Option<CutOff>>(&alice.zome("administration"), "cut_off_for", m.clone())
        .await
        .expect("Alice sees how far Mallory's chain has reached");
    let list2 = admin_list(
        &founders,
        &dna,
        2,
        vec![a.clone(), b.clone()],
        vec![cut],
        Some(list1.clone()),
    )
    .await;
    publish_list(&conductors[0], alice, list2)
        .await
        .expect("the founders' list 2");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(!seated(&conductors[0], alice, &m).await, "off the latest list, Mallory holds no seat");

    // A fresh seat on list 1, which still names her.
    let replay = forge_seat(&conductors, &mallory, &m, &list1)
        .await
        .expect("validation accepts a second seat on a list that names her");
    index_under_mallory(&conductors, &mallory, &replay).await;
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(
        !seated(&conductors[1], bob, &m).await,
        "dropped, a fresh seat on an older list counts for nothing"
    );
    assert!(seated(&conductors[1], bob, &a).await, "Alice holds her seat");
    assert!(seated(&conductors[1], bob, &b).await, "Bob holds his");

    // Holding an old seat, she writes herself an admin grant on it.
    let by_her = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "admin".to_string(),
            holder: m.clone(),
            scope: None,
            authority: Authority::Grant(on_line),
        },
    )
    .await;
    refused(
        &by_her,
        "seated by an admin list, not by a grant",
        "Mallory granting herself a seat on her old one",
    );
}

/// An organisation's coordinators sit on its own lists, as administrators sit on
/// the network's (spike for #616, stage B). Bob is the network's administrator,
/// seated on its list 0. Alice claims an organisation with founding keys of its
/// own, two of three, made for it and not her own key. Its claim is fixed:
/// a claim with no keys on a founded network is refused, as is one naming her
/// own key; her edit that leaves the keys out keeps them, and an edit from
/// Mallory's modified client that swaps them, once she coordinates, is refused.
///
/// The organisation's founders sign its list 0, naming Alice. She takes her
/// seat at once, but it counts only once Bob accepts the organisation.
/// Administrators moderate it and do not coordinate it (ruling 20): Bob's edit
/// is refused by the app, and Mallory's modified client, writing an edit and a
/// membership link on her administrator's seat, is refused by validation.
/// Administrators have no reach: Bob cannot make Mallory a coordinator by a
/// grant. The founders' list 1 adds Mallory, and Bob, whom the organisation
/// asks for help; Bob takes his seat and edits it. Mallory takes hers; her
/// modified client then tries a coordinator grant on it and a revocation of
/// Alice's seat, both refused. The founders' list 2 drops both, each with a
/// cut-off: she coordinates nothing, and Bob's next edit is refused. Readers
/// pass over two edits validation cannot refuse (Sam, 3 December): Mallory's
/// on her dropped seat, and, once her own organisation is accepted, her edit
/// of it without a grant; they show what administrators approved. An
/// acceptance naming another entity's record as approved is refused.
///
/// A second organisation, with founding keys of its own, keeps its own line:
/// its list 0 names Alice too, which is a different list from the first's
/// list 0, since the scope is part of a list's content; a list of the second
/// following the first's is refused; the first's keys sign nothing for the
/// second; a seat in the second resting on the first's list is refused; and a
/// founding key is never named on a list. Mallory, an administrator the
/// network's list 1 has dropped, writes an acceptance of the second
/// organisation with her modified client: it is valid, and does not count.
///
/// **To make it go red:** in `zomes/coordinator/administration/src/grants.rs`,
/// make `organization_accepted` return `Ok(true)`: Alice's seat counts before
/// acceptance. Or take the acceptance check out of `named_but_unseated`: Alice
/// is reported as seated before it. Or take the seat and act checks out of `organization_accepted`:
/// Mallory's acceptance counts. Or make `seat_counts` skip the line for an organisation:
/// Mallory still coordinates after list 2 drops her. Or, in
/// `zomes/integrity/administration/src/grants.rs`, take out the
/// `CoordinatorSeatedByList` check under `Authority::Grant`: her coordinator
/// grant is written. Or, in `utils/src/grants.rs`, leave `scope` out of
/// `AdminList::content`: the second organisation's list 0 is read as a copy of
/// the first's. Or, in `zomes/integrity/users_organizations/src/organization.rs`,
/// take out the `FoundingKeysFixed` check: the seated coordinator's edit that swaps
/// the keys is written.
/// Or, in `update_organization`, stop carrying the claim over: the honest edit
/// without the keys is refused. Or, in `utils/src/grants.rs`, make
/// `check_coordinate` skip the role check: the edit on Mallory's
/// administrator's seat is written. Or, in
/// `zomes/integrity/users_organizations/src/organization.rs`, take out the
/// organisation-with-lists return in the membership rule: her membership link
/// is written on the status route. Or, in `require_coordinate`, always ask for
/// `Coordinate`: the app lets Bob's edit as an administrator through, and
/// validation refuses it with "an administrator moderates it only" instead of
/// the app's "Not a coordinator". Or, in `standing_edits`, count every edit
/// without a grant: Mallory's edit after acceptance is shown. Or count every
/// edit with a grant: her edit on a dropped seat is shown. Or, in
/// `validate_create_link_accepted_entity`, skip the approved record's check:
/// the acceptance naming her profile is written.
#[tokio::test(flavor = "multi_thread")]
async fn an_organisations_coordinators_sit_on_its_own_lists() {
    let (conductors, cells, mallory, founding) = setup_a_founded_network(2, 3, 2).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let at = conductors.len() - 1;
    let keys = &conductors[0];
    let dna = alice.cell_id().dna_hash().clone();
    let (a, b, m) = (
        alice.agent_pubkey().clone(),
        bob.agent_pubkey().clone(),
        mallory.agent_pubkey().clone(),
    );

    // Bob and Mallory are the network's administrators, to begin with.
    let network0 = founders_list_0(keys, &founding, &conductors[1], bob, vec![b.clone(), m.clone()]).await;
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    take_seat(&conductors[1], bob, &network0).await.expect("Bob takes his seat");
    let mallorys_admin_seat = take_seat(&conductors[at], &mallory, &network0)
        .await
        .expect("Mallory takes hers");
    let mut users = Vec::new();
    for (conductor, cell, name) in [(&conductors[0], alice, "Alice"), (&conductors[at], &mallory, "Mallory")] {
        let user: Record = conductor
            .call(&cell.zome("users_organizations"), "create_user", sample_user(name))
            .await;
        users.push(user.action_address().clone());
    }
    let mallorys_user = users[1].clone();

    // The organisation's own founding keys, held apart from anyone's agent key.
    let mut org_keys = Vec::new();
    for _ in 0..3 {
        org_keys.push(SweetAgents::one(keys.keystore()).await);
    }
    let org_founders = [(keys, &org_keys[0]), (keys, &org_keys[1])];

    // The claim.
    refused(
        &claim_organization(&conductors[0], alice, "No keys", None, None).await,
        "carries its founding keys and quorum",
        "a claim with no founding keys on a founded network",
    );
    refused(
        &claim_organization(&conductors[0], alice, "Her own key", Some(vec![a.clone()]), Some(1)).await,
        "not its creator's own key",
        "a claim naming the creator's own key",
    );
    let org = claim_organization(&conductors[0], alice, "Alice's", Some(org_keys.clone()), Some(2))
        .await
        .expect("a claim with two of three founding keys");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    let org_record: Record = conductors[0]
        .call::<_, Option<Record>>(&alice.zome("users_organizations"), "get_latest_organization_record", org.clone())
        .await
        .expect("Alice reads her organisation");
    // An honest edit that leaves the keys out keeps them: the app carries the claim over.
    let edited: Result<Record, String> = reason(
        conductors[0]
            .call_fallible(
                &alice.zome("users_organizations"),
                "update_organization",
                serde_json::json!({
                    "original_action_hash": org,
                    "previous_action_hash": org_record.action_address(),
                    "updated_organization": sample_organization("Alice's, renamed"),
                }),
            )
            .await,
    );
    edited.expect("an edit without the keys is written, with the claim's keys");
    // The edit swapping the keys comes later, from a seated coordinator, so that only
    // the claim rule can refuse it.

    // List 0, and a seat that counts only once the organisation is accepted.
    let list0 = scoped_list(&org_founders, &dna, Some(org.clone()), 0, vec![a.clone()], vec![], None).await;
    let list0 = publish_list(&conductors[0], alice, list0)
        .await
        .expect("the organisation's founders sign its list 0");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    take_seat(&conductors[0], alice, &list0)
        .await
        .expect("Alice takes the seat list 0 offers her");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(
        !coordinates(&conductors[1], bob, &a, &org).await,
        "before the organisation is accepted, its list 0 seats nobody"
    );
    let pending: Vec<(AgentPubKey, Unseated)> = conductors[1]
        .call(&bob.zome("administration"), "named_but_unseated", Some(org.clone()))
        .await;
    assert_eq!(
        pending,
        vec![(a.clone(), Unseated::OrganizationNotAccepted)],
        "the drafting screen says why Alice holds no seat yet"
    );
    accept_entity(&conductors[1], bob, ENTITY_ORGANIZATIONS, org.clone()).await;
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(coordinates(&conductors[1], bob, &a, &org).await, "accepted, Alice coordinates it");
    let accepted: Vec<Link> = conductors[1]
        .call(&bob.zome("administration"), "get_accepted_entities", ENTITY_ORGANIZATIONS)
        .await;
    let accepted_index = accepted
        .first()
        .expect("Bob's acceptance is in the index")
        .base
        .clone();
    // An acceptance names the record it approved, and that record must be the
    // organisation's: Mallory, a live administrator, names her user profile instead.
    let mut naming_another = mallorys_admin_seat.get_raw_39().to_vec();
    naming_another.extend_from_slice(mallorys_user.get_raw_39());
    let approving_another = forge_link(
        &conductors[at],
        &mallory,
        accepted_index.clone(),
        org.clone().into(),
        zome_index(&conductors[at], &mallory, "administration_integrity").await,
        ACCEPTED_ENTITY_LINK,
        naming_another,
    )
    .await;
    refused(
        &approving_another,
        "a record of the entity it accepts",
        "an acceptance naming another entity's record as approved",
    );

    // Administrators moderate an organisation with lists and do not coordinate it
    // (ruling 20). Bob, a live administrator, is refused by the app; Mallory, live too,
    // writes with her administrator's seat and is refused by validation.
    let refused_edit = |text: Result<Record, String>, what: &str| match text {
        Ok(record) => panic!("{what} should be refused, but was written as {}", record.action_address()),
        Err(text) => assert!(text.contains("Not a coordinator"), "{what} should be refused as not a coordinator; got {text}"),
    };
    refused_edit(
        edit_as(&conductors[1], bob, &org, "Bob's fix").await,
        "Bob, an administrator, editing the organisation",
    );
    let latest = latest_organization(&conductors[at], &mallory, &org).await;
    let by_admin_seat = forge_update(
        &conductors[at],
        &mallory,
        latest.action_address(),
        Organization { grant: Some(mallorys_admin_seat.clone()), ..organization_as_claimed(&latest) },
    )
    .await;
    refused(&by_admin_seat, "an administrator moderates it only", "an edit resting on an administrator's seat");
    let users_organizations = zome_index(&conductors[at], &mallory, "users_organizations_integrity").await;
    let joined = forge_link(
        &conductors[at],
        &mallory,
        org.clone().into(),
        mallorys_user.clone().into(),
        users_organizations,
        ORGANIZATION_MEMBERS_LINK,
        mallorys_admin_seat.get_raw_39().to_vec(),
    )
    .await;
    refused(&joined, "changing an organisation's members is a role act", "a membership link resting on an administrator's seat");

    // The network's founders drop Mallory as an administrator, with a cut-off.
    let her_admin_cut: CutOff = conductors[1]
        .call::<_, Option<CutOff>>(&bob.zome("administration"), "cut_off_for", m.clone())
        .await
        .expect("Bob sees how far Mallory's chain has reached");
    let network1 = admin_list(
        &[(keys, &founding[0]), (keys, &founding[1])],
        &dna,
        1,
        vec![b.clone()],
        vec![her_admin_cut],
        Some(network0.clone()),
    )
    .await;
    publish_list(&conductors[1], bob, network1).await.expect("the network founders' list 1");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();

    // Administrators have no reach.
    let by_admin: Result<ActionHash, String> = reason(
        conductors[1]
            .call_fallible(
                &bob.zome("administration"),
                "grant_role",
                serde_json::json!({ "role": "OrgCoordinator", "holder": m, "scope": org }),
            )
            .await,
    );
    refused(&by_admin, "by its lists", "Bob making Mallory a coordinator by a grant");

    // List 1 adds Mallory, and Bob, the administrator the organisation asks for help: the
    // escape hatch is the organisation's own consent. Mallory's modified client then tries
    // a grant and a revocation.
    let list1 = scoped_list(&org_founders, &dna, Some(org.clone()), 1, vec![a.clone(), m.clone(), b.clone()], vec![], Some(list0.clone())).await;
    let list1 = publish_list(&conductors[0], alice, list1).await.expect("the founders' list 1");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    let her_seat = take_seat(&conductors[at], &mallory, &list1)
        .await
        .expect("Mallory takes the seat list 1 offers her");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(coordinates(&conductors[1], bob, &m, &org).await, "on list 1, Mallory coordinates it");
    take_seat(&conductors[1], bob, &list1)
        .await
        .expect("Bob takes the seat the organisation offers him");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    edit_as(&conductors[1], bob, &org, "Bob's fix")
        .await
        .expect("seated on the organisation's list, Bob edits it");
    // Seated, Mallory passes the coordinator check, so only the claim rule stands
    // between her and swapping the keys (Aria's r19 S4: before she was seated, the
    // coordinator check refused a swap too, so it could not show the claim rule alone).
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    let latest = latest_organization(&conductors[at], &mallory, &org).await;
    let swapped_as_coordinator = forge_update(
        &conductors[at],
        &mallory,
        latest.action_address(),
        Organization {
            grant: Some(her_seat.clone()),
            founding_keys: Some(vec![m.clone()]),
            founding_quorum: Some(1),
            ..organization_as_claimed(&latest)
        },
    )
    .await;
    refused(
        &swapped_as_coordinator,
        "fixed by its claim",
        "a coordinator's edit that swaps the founding keys",
    );
    let alices_seat = grant_over(&conductors[1], bob, &a, "Dissolve", &org)
        .await
        .expect("Alice's seat");
    let administration = zome_index(&conductors[at], &mallory, "administration_integrity").await;
    let by_grant = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "org_coordinator".to_string(),
            holder: m.clone(),
            scope: Some(org.clone()),
            authority: Authority::Grant(her_seat.clone()),
        },
    )
    .await;
    refused(&by_grant, "by its lists", "a coordinator grant resting on her seat");
    let unseat = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_REVOCATION,
        RoleRevocation { grant: alices_seat, authority: her_seat.clone(), reason: "taken".to_string() },
    )
    .await;
    refused(&unseat, "by its lists", "Mallory revoking Alice's seat");

    // List 2 drops her and Bob, each with a cut-off: every list records one for each
    // member it drops (`RemovalNeedsCutOff`).
    let cut: CutOff = conductors[0]
        .call::<_, Option<CutOff>>(&alice.zome("administration"), "cut_off_for", m.clone())
        .await
        .expect("Alice sees how far Mallory's chain has reached");
    let bobs_cut: CutOff = conductors[0]
        .call::<_, Option<CutOff>>(&alice.zome("administration"), "cut_off_for", b.clone())
        .await
        .expect("Alice sees how far Bob's chain has reached");
    let list2 = scoped_list(
        &org_founders,
        &dna,
        Some(org.clone()),
        2,
        vec![a.clone()],
        vec![cut, bobs_cut],
        Some(list1.clone()),
    )
    .await;
    publish_list(&conductors[0], alice, list2).await.expect("the founders' list 2");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(!coordinates(&conductors[1], bob, &m, &org).await, "dropped, Mallory coordinates nothing");
    refused_edit(
        edit_as(&conductors[1], bob, &org, "Bob's second fix").await,
        "Bob editing once list 2 leaves him off",
    );
    assert!(coordinates(&conductors[1], bob, &a, &org).await, "Alice still coordinates it");

    // Dropped, Mallory's modified client edits on her old seat. Validation cannot see
    // that list 2 dropped her, so the edit is written; readers pass over it (Sam,
    // 3 December).
    let shown = latest_organization(&conductors[1], bob, &org).await;
    let latest = latest_organization(&conductors[at], &mallory, &org).await;
    let ghost = forge_update(
        &conductors[at],
        &mallory,
        latest.action_address(),
        Organization {
            name: "Mallory's now".to_string(),
            grant: Some(her_seat.clone()),
            ..organization_as_claimed(&latest)
        },
    )
    .await
    .expect("validation cannot see that a list dropped her, so the edit is written");
    // Readers find an organisation's edits by its update links, so her client writes one
    // too (Aria, r22: without it no reader ever looks at the edit).
    forge_link(
        &conductors[at],
        &mallory,
        org.clone().into(),
        ghost.into(),
        users_organizations,
        ORGANIZATION_UPDATES_LINK,
        vec![],
    )
    .await
    .expect("her update link for that edit is written");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert_eq!(
        latest_organization(&conductors[1], bob, &org).await.action_address(),
        shown.action_address(),
        "readers pass over an edit by a coordinator a list has dropped"
    );

    // A creator edits without a grant only until her organisation is accepted. Mallory
    // claims one of her own and revises it as a proposal; once Bob accepts it, her
    // modified client edits it again without a grant.
    let her_key = SweetAgents::one(keys.keystore()).await;
    let hers = claim_organization(&conductors[at], &mallory, "Mallory's", Some(vec![her_key]), Some(1))
        .await
        .expect("Mallory claims an organisation of her own");
    let proposal = edit_as(&conductors[at], &mallory, &hers, "Mallory's, revised")
        .await
        .expect("before acceptance, her own edit needs no grant");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert_eq!(
        latest_organization(&conductors[1], bob, &hers).await.action_address(),
        proposal.action_address(),
        "before acceptance, the creator's edit is shown"
    );
    accept_entity(&conductors[1], bob, ENTITY_ORGANIZATIONS, hers.clone()).await;
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    let after = forge_update(
        &conductors[at],
        &mallory,
        proposal.action_address(),
        Organization {
            name: "Mallory's, after".to_string(),
            grant: None,
            ..organization_as_claimed(&proposal)
        },
    )
    .await
    .expect("validation cannot see the acceptance, so her edit without a grant is written");
    forge_link(
        &conductors[at],
        &mallory,
        hers.clone().into(),
        after.into(),
        users_organizations,
        ORGANIZATION_UPDATES_LINK,
        vec![],
    )
    .await
    .expect("her update link for that edit is written");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert_eq!(
        latest_organization(&conductors[1], bob, &hers).await.action_address(),
        proposal.action_address(),
        "after acceptance, readers show the record administrators approved, not the creator's later edit"
    );

    // A second organisation keeps its own line.
    let mut other_keys = Vec::new();
    for _ in 0..3 {
        other_keys.push(SweetAgents::one(keys.keystore()).await);
    }
    let other = claim_organization(&conductors[0], alice, "Alice's other", Some(other_keys.clone()), Some(2))
        .await
        .expect("a second claim, with keys of its own");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    let other_founders = [(keys, &other_keys[0]), (keys, &other_keys[1])];
    let other0 = scoped_list(&other_founders, &dna, Some(other.clone()), 0, vec![a.clone()], vec![], None).await;
    let other0 = publish_list(&conductors[0], alice, other0)
        .await
        .expect("the second organisation's founders sign its list 0");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(
        matches!(latest_of(&conductors[1], bob, &other).await, LatestAdminList::One { hash, .. } if hash == other0),
        "the second organisation's list 0 is its own"
    );

    // Dropped, Mallory's modified client accepts the second organisation on her old seat.
    let admin_zome = zome_index(&conductors[at], &mallory, "administration_integrity").await;
    forge_link(
        &conductors[at],
        &mallory,
        accepted_index,
        other.clone().into(),
        admin_zome,
        ACCEPTED_ENTITY_LINK,
        mallorys_admin_seat.get_raw_39().to_vec(),
    )
    .await
    .expect("validation cannot see that a list dropped her, so the acceptance is written");
    take_seat(&conductors[0], alice, &other0)
        .await
        .expect("Alice takes the seat the second organisation's list 0 offers her");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(
        !coordinates(&conductors[1], bob, &a, &other).await,
        "an acceptance by an administrator a list has dropped does not count"
    );
    assert!(
        matches!(latest_of(&conductors[1], bob, &org).await, LatestAdminList::One { list, .. } if list.number == 2),
        "the first organisation's line is untouched"
    );
    // Numbered as list 1's successor, so only the scope is wrong.
    let following = scoped_list(&other_founders, &dna, Some(other.clone()), 2, vec![a.clone()], vec![], Some(list1.clone())).await;
    refused(
        &publish_list(&conductors[0], alice, following).await,
        "keeps the scope of the list it follows",
        "the second organisation's list following the first's",
    );
    let borrowed = scoped_list(&org_founders, &dna, Some(other.clone()), 0, vec![m.clone()], vec![], None).await;
    refused(
        &publish_list(&conductors[at], &mallory, borrowed).await,
        "below its quorum: 0 valid",
        "the first organisation's keys signing for the second",
    );
    let crossed = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "org_coordinator".to_string(),
            holder: m.clone(),
            scope: Some(other.clone()),
            authority: Authority::List(list1.clone()),
        },
    )
    .await;
    refused(&crossed, "scope of the admin list it rests on", "a seat in the second resting on the first's list");
    let founder_named = scoped_list(&other_founders, &dna, Some(other.clone()), 1, vec![a.clone(), other_keys[2].clone()], vec![], Some(other0)).await;
    refused(
        &publish_list(&conductors[0], alice, founder_named).await,
        "a founding key is never granted a role",
        "a founding key named on the second organisation's list",
    );
}

/// What an honest app sees of a second chain. Alice and Bob take their seats on
/// the founders' list 0; the founders' list 1 names Bob alone, which drops
/// Alice. She installs the app again with her own key on a conductor of her own
/// that can reach nobody, so it starts a second chain from genesis, and writes
/// her profile there. Her original machine is retired and the new data folder
/// moved to a conductor on the network, as a backup restored on a new machine
/// would be. Bob, reading her chain from the network, sees two actions at the
/// same positions: her chain reads as forked, which is the read-side rule's
/// input. No shared earlier action is branched, so no warrant is expected; the
/// count is printed, not asserted.
///
/// (Installing online instead does not get this far in Holochain 0.7.0: her
/// old chain arrives first, and the new install cannot write, `HeadMoved`.)
///
/// **To make it go red:** in `zomes/coordinator/administration/src/grants.rs`,
/// make `chain_standing` return `forked: false`. Bob never sees the fork.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_administrator_who_reinstalls_writes_on_a_chain_that_reads_as_forked() {
    let (conductors, cells, _mallory, founding, dna_file) =
        setup_a_founded_network_with_dna(2, 3, 2).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let keys = &conductors[0];
    let dna = alice.cell_id().dna_hash().clone();
    let (a, b) = (alice.agent_pubkey().clone(), bob.agent_pubkey().clone());

    let list0 = founders_list_0(keys, &founding, &conductors[1], bob, vec![a.clone(), b.clone()]).await;
    await_consistency_s(30, [alice, bob]).await.unwrap();
    assert!(take_seat(&conductors[1], bob, &list0).await.is_ok(), "Bob is seated");
    let alices = take_seat(&conductors[0], alice, &list0).await;
    assert!(alices.is_ok(), "Alice is seated; got {alices:?}");
    await_consistency_s(30, [alice, bob]).await.unwrap();
    // The founders' list 1 names Bob alone, which drops Alice.
    let cut: CutOff = conductors[1]
        .call::<_, Option<CutOff>>(&bob.zome("administration"), "cut_off_for", a.clone())
        .await
        .expect("Bob sees how far Alice's chain has reached");
    let list1 = admin_list(
        &[(keys, &founding[0]), (keys, &founding[1])],
        &dna,
        1,
        vec![b.clone()],
        vec![cut],
        Some(list0),
    )
    .await;
    let removed = publish_list(&conductors[1], bob, list1).await;
    assert!(removed.is_ok(), "the founders' list 1 names Bob alone; got {removed:?}");
    await_consistency_s(30, [alice, bob]).await.unwrap();
    let before = standing(&conductors[1], bob, &a).await;
    assert!(before.sound(), "before the reinstall, Bob sees one sound chain for Alice; got {before:?}");

    // Alice installs again with her own key, on a conductor that can reach nobody.
    let mut alone = isolated_conductor(&conductors[0]).await;
    let (alice_alone,) = alone
        .setup_app_for_agent("requests_and_offers", a.clone(), &[dna_file])
        .await
        .expect("Alice installs again with her own key")
        .into_tuple();
    let _: Record = alone
        .call(
            &alice_alone.zome("users_organizations"),
            "create_user",
            sample_user("Alice, again"),
        )
        .await;

    // Her original machine is retired, and the new chain goes online on another.
    let mut conductors = conductors;
    conductors[0].shutdown().await;
    alone.shutdown().await;
    let online = moved_online(&conductors[0], alone.db_path()).await;
    meet(&conductors[1], &online).await;

    let after = standing_once_forked(&conductors[1], bob, &a, false).await;
    println!("Bob's view of Alice's chain after the reinstall: {after:?}");
    assert!(after.forked, "Bob sees Alice's chain as forked; got {after:?}");
    assert!(!after.sound(), "the read-side rule would void her grants");
}

/// Holochain 0.7.0 accepts `restore_from_dht` on install but still runs
/// genesis: on a conductor that can reach nobody, so that nothing can arrive by
/// gossip, an install with Alice's key and the flag set leaves a source chain
/// that has genesis in it. A restore that worked would have suppressed genesis
/// and waited for her chain (`AwaitingRestore`). So today, restoring a member
/// with only their key starts a second chain. When Holochain restores, this
/// fails, and the back-up-and-restore design is updated.
///
/// There is no red leg in our code: what this pins is Holochain's behaviour.
#[tokio::test(flavor = "multi_thread")]
async fn in_holochain_0_7_0_restore_from_dht_still_runs_genesis() {
    let (conductors, cells, _mallory, _founding, dna_file) =
        setup_a_founded_network_with_dna(2, 3, 2).await;
    let alice = &cells[0];
    let dna = alice.cell_id().dna_hash().clone();

    let alone = isolated_conductor(&conductors[0]).await;
    let bundle = app_bundle_from_dnas(&[dna_file], false, None).await;
    let installed = alone
        .raw_handle()
        .install_app_bundle(InstallAppPayload {
            source: AppBundleSource::Bytes(bundle.pack().expect("the bundle packs")),
            agent_key: Some(alice.agent_pubkey().clone()),
            installed_app_id: Some("restored".to_string()),
            network_seed: None,
            roles_settings: None,
            ignore_genesis_failure: false,
            restore_from_dht: true,
        })
        .await;
    let status = installed.as_ref().map(|app| app.status.clone()).map_err(|e| format!("{e:?}"));
    println!("install with restore_from_dht: {status:?}");
    assert!(installed.is_ok(), "the install is accepted; got {status:?}");
    assert!(
        !matches!(status, Ok(AppStatus::AwaitingRestore)),
        "Holochain 0.7.0 does not wait for a restore; got {status:?}"
    );
    // Read only once the status shows no restore is pending: an empty chain
    // would make this read fail.
    let length = alone.get_agent_source_chain(alice.agent_pubkey(), &dna).await.len();
    println!("source chain length: {length:?}");
    assert!(
        matches!(length, Ok(n) if n > 0),
        "genesis ran despite restore_from_dht; source chain length {length:?}"
    );
}

/// A stale copy of a member's app data, put back and written to, branches her
/// chain from a record the network already holds: a true fork. Holochain
/// warrants it, and peers block her. Alice's data is copied while her conductor
/// is stopped; she then writes her profile. Her conductor is retired, the old
/// copy is put on a conductor that can reach nobody, and she writes a profile
/// again there, from the earlier record, as someone restoring a backup while
/// offline might. That data then goes online. Bob sees her chain as forked, a
/// warrant against her is held (by Bob or an authority he asks), and Bob has
/// blocked her. Alice and Bob took their seats on the founders' list 0, which
/// names both: once her chain reads as forked, Alice holds no seat
/// though the list still names her, and Bob keeps his.
///
/// This is the hazard in backing up by copying app data: a copy older than the
/// last write must never be used to write. It is also the branch fork the
/// design leaves to Holochain to warrant.
///
/// **To make it go red:** in `zomes/coordinator/administration/src/grants.rs`,
/// make `chain_standing` return `warrants: 0`; or make `seat_allowed_in` skip
/// its `chain_standing` check: Alice still holds a seat. Or, in
/// `named_but_unseated`, take out the chain check: Alice is not reported.
#[tokio::test(flavor = "multi_thread")]
async fn a_stale_copy_of_a_members_data_written_to_offline_is_warranted() {
    let (mut conductors, cells, _mallory, founding, _dna) =
        setup_a_founded_network_with_dna(2, 3, 2).await;
    let (alice, bob) = (cells[0].clone(), cells[1].clone());
    let list0 = founders_list_0(
        &conductors[0],
        &founding,
        &conductors[1],
        &bob,
        vec![alice.agent_pubkey().clone(), bob.agent_pubkey().clone()],
    )
    .await;
    await_consistency_s(60, [&alice, &bob]).await.unwrap();
    for (i, cell) in [(0, &alice), (1, &bob)] {
        let seat = take_seat(&conductors[i], cell, &list0).await;
        assert!(seat.is_ok(), "each takes the seat list 0 offers; got {seat:?}");
    }
    await_consistency_s(60, [&alice, &bob]).await.unwrap();
    assert!(seated(&conductors[1], &bob, alice.agent_pubkey()).await, "on list 0, Alice holds a seat");

    // The copy, taken while Alice's conductor is stopped.
    let copy = std::env::temp_dir().join(format!("ro-stale-copy-{}", Timestamp::now().as_micros()));
    conductors[0].shutdown().await;
    copy_folder(conductors[0].db_path(), &copy);
    conductors[0].startup().await;
    conductors.exchange_peer_info().await;

    // Alice writes after the copy was taken, and the network holds it. A restarted
    // conductor cannot dial until its relay has answered, and neither `startup` nor a
    // peer exchange waits for that (Bob still holds her entry from before), so her
    // first write is retried while the transport says so. A zome call that fails
    // writes nothing, so the retry is safe; any other error fails at once.
    let mut written = false;
    for _ in 0..60 {
        match conductors[0]
            .call_fallible::<_, Record>(
                &alice.zome("users_organizations"),
                "create_user",
                sample_user("Alice"),
            )
            .await
        {
            Ok(_) => {
                written = true;
                break;
            }
            Err(error) if format!("{error:?}").contains("home relay URL is known") => {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
            Err(error) => panic!("Alice's write after the restart failed: {error:?}"),
        }
    }
    assert!(written, "Alice's restarted conductor never reached its relay");
    await_consistency_s(60, [&alice, &bob]).await.unwrap();
    let before = standing(&conductors[1], &bob, alice.agent_pubkey()).await;
    assert!(before.sound(), "one chain so far; got {before:?}");

    // Her machine is retired; the old copy is restored on one that can reach
    // nobody, and she writes again from the earlier record.
    conductors[0].shutdown().await;
    let mut alone = isolated_conductor(&conductors[0]).await;
    alone.shutdown().await;
    empty_folder(alone.db_path());
    copy_folder(&copy, alone.db_path());
    let _ = std::fs::remove_dir_all(&copy);
    alone.startup().await;
    let alice_alone = alone.get_sweet_cell(alice.cell_id().clone()).expect("her cell, from the copy");
    let _: Record = alone
        .call(&alice_alone.zome("users_organizations"), "create_user", sample_user("Alice, from the copy"))
        .await;

    // That data goes online.
    alone.shutdown().await;
    let online = moved_online(&conductors[0], alone.db_path()).await;
    meet(&conductors[1], &online).await;

    // Poll until Bob sees the fork, holds or is told of a warrant, and has blocked her.
    let target = BlockTargetId::Cell(CellId::new(
        alice.cell_id().dna_hash().clone(),
        alice.agent_pubkey().clone(),
    ));
    let mut after = standing(&conductors[1], &bob, alice.agent_pubkey()).await;
    let mut blocked = false;
    for _ in 0..180 {
        blocked = conductors[1].holochain_p2p().is_blocked(target.clone()).await.unwrap();
        if after.forked && after.warrants > 0 && blocked {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        after = standing(&conductors[1], &bob, alice.agent_pubkey()).await;
    }
    println!("Bob's view of Alice's chain after the stale copy wrote: {after:?}; blocked: {blocked}");
    assert!(after.forked, "Bob sees Alice's chain as forked; got {after:?}");
    assert!(after.warrants > 0, "a warrant against Alice is held; got {after:?}");
    assert!(blocked, "Bob blocks Alice");
    let her_grants: Vec<Record> = conductors[1]
        .call(&bob.zome("administration"), "get_agent_grants", alice.agent_pubkey().clone())
        .await;
    assert!(
        !her_grants.is_empty(),
        "Bob still sees Alice's grant, so a lost seat is the rule's doing"
    );
    assert!(
        !seated(&conductors[1], &bob, alice.agent_pubkey()).await,
        "forked, Alice holds no seat, though list 0 names her"
    );
    assert!(seated(&conductors[1], &bob, bob.agent_pubkey()).await, "Bob keeps his seat");
    assert_eq!(
        unseated(&conductors[1], &bob).await,
        vec![(alice.agent_pubkey().clone(), Unseated::ChainNotSound)],
        "list 0 names Alice, whose chain reads as forked"
    );
}

/// A conductor sharing `keys_from`'s keystore, on a network of its own: it can
/// reach no other peer, so nothing arrives by gossip. `keys_from` may be
/// stopped: its keystore outlives it.
async fn isolated_conductor(keys_from: &SweetConductor) -> SweetConductor {
    SweetConductor::create_with_defaults(
        SweetConductorConfig::standard(),
        Some(keys_from.keystore()),
        Some(SweetLocalRendezvous::new().await),
    )
    .await
}

/// A conductor on `like`'s network, sharing its keystore, holding a copy of the
/// data folder `from`: a backup restored on a machine that is online.
async fn moved_online(like: &SweetConductor, from: &std::path::Path) -> SweetConductor {
    let mut online = SweetConductor::create_with_defaults(
        SweetConductorConfig::standard(),
        Some(like.keystore()),
        like.get_rendezvous_config(),
    )
    .await;
    online.shutdown().await;
    empty_folder(online.db_path());
    copy_folder(from, online.db_path());
    online.startup().await;
    online
}

/// Tell `a` and `b` about each other, retrying until both have agent info to
/// share: a conductor just started has none until its relay answers.
async fn meet(a: &SweetConductor, b: &SweetConductor) {
    for _ in 0..30 {
        if SweetConductor::exchange_peer_info([a, b]).await {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    panic!("the two conductors never exchanged peer info");
}

/// Bob's reading of `agent`'s chain, once.
async fn standing(conductor: &SweetConductor, bob: &SweetCell, agent: &AgentPubKey) -> ChainStanding {
    conductor
        .call(&bob.zome("administration"), "chain_standing", agent.clone())
        .await
}

/// Bob's reading of `agent`'s chain, polled for up to six minutes (longer than
/// Holochain's five-minute republish interval) until it reads as forked (and,
/// if `warranted`, until a warrant is held too).
async fn standing_once_forked(
    conductor: &SweetConductor,
    bob: &SweetCell,
    agent: &AgentPubKey,
    warranted: bool,
) -> ChainStanding {
    let mut seen = standing(conductor, bob, agent).await;
    for _ in 0..180 {
        if seen.forked && (!warranted || seen.warrants > 0) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        seen = standing(conductor, bob, agent).await;
    }
    seen
}

fn copy_folder(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).expect("the copy's folder");
    for item in std::fs::read_dir(from).expect("the data folder reads") {
        let item = item.expect("a data folder entry");
        let target = to.join(item.file_name());
        if item.file_type().expect("its type").is_dir() {
            copy_folder(&item.path(), &target);
        } else {
            std::fs::copy(item.path(), &target).expect("the file copies");
        }
    }
}

fn empty_folder(folder: &std::path::Path) {
    for item in std::fs::read_dir(folder).expect("the data folder reads") {
        let path = item.expect("a data folder entry").path();
        if path.is_dir() {
            std::fs::remove_dir_all(&path).expect("the folder goes");
        } else {
            std::fs::remove_file(&path).expect("the file goes");
        }
    }
}

/// The last gap: a removed administrator who grants herself again. The
/// founders' list 0 names Alice, Bob and Mallory, and each takes their seat. Mallory, still seated, grants Alice the member role. On a founded
/// network no one administrator removes another, so Alice's revocation of
/// Mallory's seat is refused. Instead Alice and Bob, a majority of list 0, sign
/// list 1 without her, with a cut-off at how far her chain had reached as Alice
/// saw it.
///
/// Mallory, with a modified client, then tries to write herself an admin grant
/// resting on her old seat: refused, since an administrator is seated by a list
/// alone. She grants herself the member role on the same seat instead, and
/// indexes it under her key: validation accepts it, since it cannot see that a
/// list dropped her. She also tries to pass the seat on through a coordinator
/// grant on it: refused, since on a founded network a coordinator is seated by
/// an organisation's lists, and the scope she names is not an organisation. But on a founded network an admin grant counts only while its
/// holder is on the latest list, and a grant an administrator made counts only
/// while it stands, so honest apps refuse her: `can` returns nothing for her. Her grant to Alice, made
/// before the cut-off, still stands; her grants to herself, after it, do not,
/// nor does the one resting on them.
///
/// She also tries to take seats and grants away. Validation refuses her
/// revocation of Bob's seat. Her revocation of the member grant she gave
/// Alice is valid, but it comes after her cut-off, so honest apps ignore it.
///
/// **To make it go red** (patches in the brief), in the administration
/// coordinator: make `seat_allowed_in` return `true` once the chain is sound
/// and `stands_on_its_authority` return `true`: Mallory holds a seat again.
/// Or, in the
/// administration integrity zome, let a founded network accept a revocation of
/// an admin grant: Mallory's revocation of Bob's seat is written. (Alice's is
/// refused by the app before validation sees it.) Or make `is_revoked` count
/// any revocation: Alice loses the member grant.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_administrator_who_grants_herself_again_holds_no_seat() {
    let (conductors, cells, mallory, founding, _dna) =
        setup_a_founded_network_with_dna(2, 3, 2).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let at = conductors.len() - 1;
    let keys = &conductors[0];
    let dna = alice.cell_id().dna_hash().clone();
    let (a, b, m) = (
        alice.agent_pubkey().clone(),
        bob.agent_pubkey().clone(),
        mallory.agent_pubkey().clone(),
    );

    let list0 = founders_list_0(keys, &founding, &conductors[1], bob, vec![a.clone(), b.clone(), m.clone()]).await;
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    let mut seats = Vec::new();
    for (conductor, cell) in [(&conductors[0], alice), (&conductors[1], bob), (&conductors[at], &mallory)] {
        let seat = take_seat(conductor, cell, &list0).await;
        assert!(seat.is_ok(), "each takes the seat list 0 offers; got {seat:?}");
        seats.push(seat.unwrap());
    }
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(seated(&conductors[0], alice, &m).await, "on list 0, Mallory holds a seat");

    // Before her removal, Mallory grants Alice the member role.
    let early: ActionHash = conductors[at]
        .call(
            &mallory.zome("administration"),
            "grant_role",
            serde_json::json!({ "role": "Member", "holder": a, "scope": null }),
        )
        .await;
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();

    // No one administrator removes another: Alice cannot revoke Mallory's seat.
    // Alice and Bob sign list 1 without her instead.
    let revoked: Result<ActionHash, String> = reason(
        conductors[0]
            .call_fallible(
                &alice.zome("administration"),
                "revoke_role",
                serde_json::json!({ "grant": seats[2], "reason": "removed" }),
            )
            .await,
    );
    refused(&revoked, "removed by an admin list", "Alice revoking Mallory's seat");
    let cut: Option<CutOff> = conductors[0]
        .call(&alice.zome("administration"), "cut_off_for", m.clone())
        .await;
    let cut = cut.expect("Alice sees how far Mallory's chain has reached");
    let list1 = admin_list(
        &[(&conductors[0], &a), (&conductors[1], &b)],
        &dna,
        1,
        vec![a.clone(), b.clone()],
        vec![cut.clone()],
        Some(list0),
    )
    .await;
    let list1 = publish_list(&conductors[0], alice, list1).await;
    assert!(list1.is_ok(), "a majority of list 0 writes list 1; got {list1:?}");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();

    // Mallory's modified client: a fresh admin grant on her old seat, refused,
    // then a member grant to herself on the same seat, indexed under her key.
    let administration = zome_index(&conductors[at], &mallory, "administration_integrity").await;
    let fresh = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "admin".to_string(),
            holder: m.clone(),
            scope: None,
            authority: Authority::Grant(seats[2].clone()),
        },
    )
    .await;
    refused(&fresh, "seated by an admin list, not by a grant", "Mallory granting herself a seat again");
    let late = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "member".to_string(),
            holder: m.clone(),
            scope: None,
            authority: Authority::Grant(seats[2].clone()),
        },
    )
    .await
    .expect("and a member grant to herself on her old seat is written too");
    forge_link(
        &conductors[at],
        &mallory,
        m.clone().into(),
        late.clone().into(),
        administration,
        AGENT_GRANTS_LINK,
        late.get_raw_39().to_vec(),
    )
    .await
    .expect("indexed under her key");

    // Passing it on through a coordinator grant on her old seat.
    let step = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_GRANT,
        RoleGrant {
            role: "org_coordinator".to_string(),
            holder: m.clone(),
            scope: Some(early.clone()),
            authority: Authority::Grant(seats[2].clone()),
        },
    )
    .await;
    refused(
        &step,
        "scope is an organisation's claim",
        "a coordinator grant on her old seat, for something that is not an organisation",
    );

    // Taking away: a revocation of Bob's seat, and one of the grant she gave Alice.
    let unseat = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_REVOCATION,
        RoleRevocation { grant: seats[1].clone(), authority: seats[2].clone(), reason: "taken".to_string() },
    )
    .await;
    refused(&unseat, "removed by an admin list", "Mallory revoking Bob's seat");
    let withdrawn = forge_entry(
        &conductors[at],
        &mallory,
        administration,
        ROLE_REVOCATION,
        RoleRevocation { grant: early.clone(), authority: seats[2].clone(), reason: "taken".to_string() },
    )
    .await
    .expect("validation cannot see that a list dropped her, so the revocation is written");
    forge_link(
        &conductors[at],
        &mallory,
        early.clone().into(),
        withdrawn.into(),
        administration,
        GRANT_REVOCATIONS_LINK,
        vec![],
    )
    .await
    .expect("hung from the grant it revokes");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();

    assert!(!seated(&conductors[0], alice, &m).await, "off the latest list, Mallory holds no seat");
    assert_eq!(
        admin_grant_of(&conductors[0], alice, &m).await,
        None,
        "`can` returns no seat for her"
    );
    assert!(seated(&conductors[0], alice, &a).await, "Alice holds her seat");
    assert!(seated(&conductors[1], bob, &b).await, "Bob holds his seat");
    assert!(stands(&conductors[1], bob, &early).await, "her grant made before the cut-off stands");
    assert!(!stands(&conductors[1], bob, &late).await, "her grant made after it does not");
    let participates: Option<ActionHash> = conductors[0]
        .call(
            &alice.zome("administration"),
            "can",
            serde_json::json!({ "agent": m, "ability": "Participate", "scope": null }),
        )
        .await;
    assert_eq!(participates, None, "no grant she made after the cut-off lets her act");
    let alices: Vec<Record> = conductors[1]
        .call(&bob.zome("administration"), "get_agent_grants", a.clone())
        .await;
    assert!(
        alices.iter().any(|record| record.action_address() == &early),
        "her revocation after the cut-off does not take Alice's member grant away"
    );
    let _ = cut;
}

/// A list needs a majority of the list before it, signing a list bound to this
/// network, and every member it drops needs a genuine cut-off. On a network
/// where list 0 names Alice, Bob and Mallory, and list 1 (signed by Alice and
/// Bob) drops Mallory, each of these is refused: Mallory alone signing a list 2
/// that puts her back; Mallory alone signing a rival list 1; one founder alone
/// signing a list 0; Alice and Bob's signatures out of key order; a copy of
/// list 1 that Mallory pads with a junk signature; Alice and Bob dropping Bob
/// with no cut-off; and dropping him with a cut-off that names
/// a record of Alice's.
///
/// Then the read side. A copy of list 1, written by Mallory, is the same list:
/// list 1 is still the latest. A rival list 1, signed by Bob and Mallory (a
/// majority of list 0, since Bob joins her), forks the lists: they are
/// contested and seat nobody. While they are, an act stands only if it
/// stands on both sides: Alice's early act does, and the rival list Mallory
/// wrote after list 1 dropped her does not. The founders then sign a copy of
/// the honest list 1, and it is followed again. Last, Alice and Bob name
/// Mallory again in a list 2: a dropped key stays dropped, and her act after
/// the cut-off still does not stand. Nor does it when list 3 drops her again
/// with a later cut-off. Alice, seated on list 0, holds her seat on
/// list 1, none while the lists are contested, and hers again once settled.
///
/// **To make it go red:** in `utils/src/grants.rs`, make `majority` return
/// `n / 2`: the first refusal reads `0 valid, 1 needed`, the halved majority. Or, in the
/// administration coordinator, make `next_lists` group by record, not by
/// content: the copy contests the lists. Or make `stands_on` accept an act that stands on any
/// side of a contest: Mallory's rival list stands. Or make it skip the
/// cut-off for an author the latest list names: named again, her act stands.
/// Or make `cut_offs_of` keep only the last cut-off on the line: dropped
/// again, her act stands. Or, in `named_but_unseated`, take out the check for an
/// earlier cut-off: Mallory is reported as never having taken her seat.
#[tokio::test(flavor = "multi_thread")]
async fn an_admin_list_needs_a_majority_of_the_list_before_it() {
    let (conductors, cells, mallory, founding, _dna) =
        setup_a_founded_network_with_dna(2, 3, 2).await;
    let (alice, bob) = (&cells[0], &cells[1]);
    let at = conductors.len() - 1;
    let keys = &conductors[0];
    let dna = alice.cell_id().dna_hash().clone();
    let (a, b, m) = (
        alice.agent_pubkey().clone(),
        bob.agent_pubkey().clone(),
        mallory.agent_pubkey().clone(),
    );
    let list0 = admin_list(
        &[(keys, &founding[0]), (keys, &founding[1])],
        &dna,
        0,
        vec![a.clone(), b.clone(), m.clone()],
        vec![],
        None,
    )
    .await;
    let list0 = publish_list(&conductors[1], bob, list0).await.expect("the founders' list 0");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    take_seat(&conductors[0], alice, &list0)
        .await
        .expect("Alice takes the seat list 0 offers her");
    let first: Record = conductors[0]
        .call(&alice.zome("users_organizations"), "create_user", sample_user("Alice"))
        .await;
    let alices_record = first.signed_action.hashed.hash.clone();
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    let cut: CutOff = conductors[1]
        .call::<_, Option<CutOff>>(&bob.zome("administration"), "cut_off_for", m.clone())
        .await
        .expect("Bob sees how far Mallory's chain has reached");
    let list1 = admin_list(
        &[(&conductors[0], &a), (&conductors[1], &b)],
        &dna,
        1,
        vec![a.clone(), b.clone()],
        vec![cut.clone()],
        Some(list0.clone()),
    )
    .await;
    let list1 = publish_list(&conductors[1], bob, list1).await.expect("list 1, signed by Alice and Bob");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(seated(&conductors[1], bob, &a).await, "on list 1, Alice holds her seat");

    let back = admin_list(
        &[(&conductors[at], &m)],
        &dna,
        2,
        vec![a.clone(), b.clone(), m.clone()],
        vec![],
        Some(list1.clone()),
    )
    .await;
    refused(&publish_list(&conductors[at], &mallory, back).await, "below its quorum: 0 valid, 2 needed", "Mallory alone putting herself back");
    let rival = admin_list(
        &[(&conductors[at], &m)],
        &dna,
        1,
        vec![a.clone(), b.clone(), m.clone()],
        vec![],
        Some(list0.clone()),
    )
    .await;
    refused(&publish_list(&conductors[at], &mallory, rival).await, "below its quorum: 1 valid, 2 needed", "Mallory alone signing a rival list 1");
    let one_founder = admin_list(&[(keys, &founding[0])], &dna, 0, vec![m.clone()], vec![], None).await;
    refused(&publish_list(&conductors[at], &mallory, one_founder).await, "below its quorum: 1 valid, 2 needed", "one founder alone signing a list 0");
    let mut reordered = admin_list(
        &[(&conductors[0], &a), (&conductors[1], &b)],
        &dna,
        2,
        vec![a.clone(), b.clone()],
        vec![],
        Some(list1.clone()),
    )
    .await;
    reordered.signatures.reverse();
    refused(&publish_list(&conductors[0], alice, reordered).await, "in key order", "signatures out of key order");
    // A copy of list 1 with a signature Mallory never had: a junk one under her key.
    let mut padded = admin_list(
        &[(&conductors[0], &a), (&conductors[1], &b)],
        &dna,
        1,
        vec![a.clone(), b.clone()],
        vec![cut.clone()],
        Some(list0.clone()),
    )
    .await;
    padded.signatures.push(FounderSignature { key: m.clone(), signature: Signature([0; 64]) });
    padded.signatures.sort_by(|x, y| x.key.cmp(&y.key));
    refused(&publish_list(&conductors[at], &mallory, padded).await, "every signature on an admin list is valid", "a copy padded with a junk signature");
    let no_cut = admin_list(
        &[(&conductors[0], &a), (&conductors[1], &b)],
        &dna,
        2,
        vec![a.clone()],
        vec![],
        Some(list1.clone()),
    )
    .await;
    refused(&publish_list(&conductors[0], alice, no_cut).await, "records a cut-off for each administrator it drops", "dropping Bob with no cut-off");
    let false_cut = admin_list(
        &[(&conductors[0], &a), (&conductors[1], &b)],
        &dna,
        2,
        vec![a.clone()],
        vec![CutOff { agent: b.clone(), seq: 0, action: alices_record.clone() }],
        Some(list1.clone()),
    )
    .await;
    refused(&publish_list(&conductors[0], alice, false_cut).await, "names a record its administrator wrote", "a cut-off naming a record of Alice's");

    // A copy of list 1 is the same list.
    let copy = admin_list(
        &[(&conductors[0], &a), (&conductors[1], &b)],
        &dna,
        1,
        vec![a.clone(), b.clone()],
        vec![cut.clone()],
        Some(list0.clone()),
    )
    .await;
    assert!(publish_list(&conductors[at], &mallory, copy).await.is_ok(), "a copy is valid");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(
        matches!(latest(&conductors[0], alice).await, LatestAdminList::One { list, .. } if list.members == vec![a.clone(), b.clone()]),
        "a copy of list 1 is list 1"
    );

    // A rival list 1, signed by Bob and Mallory, forks the lists.
    let alices_cut: CutOff = conductors[1]
        .call::<_, Option<CutOff>>(&bob.zome("administration"), "cut_off_for", a.clone())
        .await
        .expect("Bob sees how far Alice's chain has reached");
    let rival = admin_list(
        &[(&conductors[1], &b), (&conductors[at], &m)],
        &dna,
        1,
        vec![b.clone(), m.clone()],
        vec![alices_cut],
        Some(list0.clone()),
    )
    .await;
    let rival = publish_list(&conductors[at], &mallory, rival)
        .await
        .expect("a majority of list 0 may sign a list 1");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert_eq!(
        latest(&conductors[0], alice).await,
        LatestAdminList::Contested { number: 1 },
        "two different lists follow list 0"
    );
    assert!(!seated(&conductors[0], alice, &a).await, "while contested, nobody holds a seat");
    assert!(
        stands(&conductors[0], alice, &alices_record).await,
        "an act Alice made before either side's cut-off still stands"
    );
    assert!(
        !stands(&conductors[0], alice, &rival).await,
        "an act Mallory made after list 1 dropped her does not, though the rival names her"
    );

    // The founders sign the honest list 1, and it is followed again.
    let settled = admin_list(
        &[(keys, &founding[0]), (keys, &founding[1])],
        &dna,
        1,
        vec![a.clone(), b.clone()],
        vec![cut],
        Some(list0),
    )
    .await;
    assert!(
        publish_list(&conductors[0], alice, settled).await.is_ok(),
        "the founders may sign any list"
    );
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(
        matches!(latest(&conductors[1], bob).await, LatestAdminList::One { list, .. } if list.members == vec![a.clone(), b.clone()]),
        "the side the founders signed is followed"
    );
    assert!(seated(&conductors[1], bob, &a).await, "settled, Alice holds her seat again");

    // Alice and Bob name Mallory again in a list 2: a dropped key stays dropped.
    let again = admin_list(
        &[(&conductors[0], &a), (&conductors[1], &b)],
        &dna,
        2,
        vec![a.clone(), b.clone(), m.clone()],
        vec![],
        Some(list1),
    )
    .await;
    let list2 = publish_list(&conductors[0], alice, again)
        .await
        .expect("a majority of list 1 writes list 2");
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(
        matches!(latest(&conductors[1], bob).await, LatestAdminList::One { list, .. } if list.number == 2),
        "list 2 is the latest"
    );
    assert_eq!(
        unseated(&conductors[1], bob).await,
        vec![(b.clone(), Unseated::NeverTookSeat), (m.clone(), Unseated::DroppedEarlier)],
        "list 2 names Bob, who never took a seat, and Mallory, who was dropped before"
    );
    assert!(
        !stands(&conductors[1], bob, &rival).await,
        "named again, Mallory's act after her cut-off still does not stand"
    );

    // Dropped a second time, with a later cut-off: she is held to the first.
    let later: CutOff = conductors[1]
        .call::<_, Option<CutOff>>(&bob.zome("administration"), "cut_off_for", m.clone())
        .await
        .expect("Bob sees how far Mallory's chain has reached");
    let list3 = admin_list(
        &[(&conductors[0], &a), (&conductors[1], &b)],
        &dna,
        3,
        vec![a.clone(), b.clone()],
        vec![later],
        Some(list2),
    )
    .await;
    assert!(
        publish_list(&conductors[0], alice, list3).await.is_ok(),
        "a majority of list 2 writes list 3"
    );
    await_consistency_s(60, [alice, bob, &mallory]).await.unwrap();
    assert!(
        !stands(&conductors[1], bob, &rival).await,
        "dropped again, her act after the first cut-off still does not stand"
    );
}

async fn latest(conductor: &SweetConductor, cell: &SweetCell) -> LatestAdminList {
    conductor
        .call(&cell.zome("administration"), "latest_admin_list", ())
        .await
}

/// A network admin list, signed by each `(conductor holding the key, signer)`.
async fn admin_list(
    signers: &[(&SweetConductor, &AgentPubKey)],
    dna: &DnaHash,
    number: u32,
    members: Vec<AgentPubKey>,
    removed: Vec<CutOff>,
    previous: Option<ActionHash>,
) -> AdminList {
    scoped_list(signers, dna, None, number, members, removed, previous).await
}

/// A list in a scope: the network's for `None`, an organisation's coordinators for its hash.
async fn scoped_list(
    signers: &[(&SweetConductor, &AgentPubKey)],
    dna: &DnaHash,
    scope: Option<ActionHash>,
    number: u32,
    members: Vec<AgentPubKey>,
    removed: Vec<CutOff>,
    previous: Option<ActionHash>,
) -> AdminList {
    let body = AdminListBody {
        dna_hash: dna.clone(),
        purpose: ADMIN_LIST_PURPOSE.to_string(),
        scope: scope.clone(),
        number,
        members: members.clone(),
        removed: removed.clone(),
        previous: previous.clone(),
    };
    let bytes = holochain_serialized_bytes::encode(&body).expect("the list serialises");
    let mut signatures = Vec::new();
    for (conductor, signer) in signers {
        let signature = conductor
            .keystore()
            .sign((*signer).clone(), bytes.clone().into())
            .await
            .expect("the signer signs");
        signatures.push(FounderSignature { key: (*signer).clone(), signature });
    }
    // A list carries its signatures in key order.
    signatures.sort_by(|x, y| x.key.cmp(&y.key));
    AdminList { scope, number, members, removed, previous, signatures }
}

async fn publish_list(conductor: &SweetConductor, cell: &SweetCell, list: AdminList) -> Result<ActionHash, String> {
    reason(
        conductor
            .call_fallible(&cell.zome("administration"), "publish_admin_list", list)
            .await,
    )
}

async fn unseated(conductor: &SweetConductor, cell: &SweetCell) -> Vec<(AgentPubKey, Unseated)> {
    conductor
        .call(&cell.zome("administration"), "named_but_unseated", None::<ActionHash>)
        .await
}

async fn coordinates(conductor: &SweetConductor, cell: &SweetCell, agent: &AgentPubKey, organization: &ActionHash) -> bool {
    conductor
        .call(
            &cell.zome("administration"),
            "holds_coordinator_seat",
            serde_json::json!({ "agent": agent, "organization": organization }),
        )
        .await
}

async fn latest_of(conductor: &SweetConductor, cell: &SweetCell, organization: &ActionHash) -> LatestAdminList {
    conductor
        .call(&cell.zome("administration"), "latest_list_of", Some(organization.clone()))
        .await
}

/// `cell` creates an organisation whose claim carries `keys` and `quorum`, through the app.
async fn claim_organization(
    conductor: &SweetConductor,
    cell: &SweetCell,
    name: &str,
    keys: Option<Vec<AgentPubKey>>,
    quorum: Option<u8>,
) -> Result<ActionHash, String> {
    let mut input = sample_organization(name);
    input.founding_keys = keys;
    input.founding_quorum = quorum;
    reason(
        conductor
            .call_fallible::<_, Record>(&cell.zome("users_organizations"), "create_organization", input)
            .await,
    )
    .map(|record| record.action_address().clone())
}

async fn seated(conductor: &SweetConductor, cell: &SweetCell, agent: &AgentPubKey) -> bool {
    conductor
        .call(&cell.zome("administration"), "holds_seat", agent.clone())
        .await
}

async fn stands(conductor: &SweetConductor, cell: &SweetCell, act: &ActionHash) -> bool {
    conductor
        .call(&cell.zome("administration"), "act_stands", act.clone())
        .await
}

/// One founding key, declared as such, founds a network of one: it signs list
/// 0 naming Alice, who takes her seat; a key of Mallory's own seats nobody.
#[tokio::test(flavor = "multi_thread")]
async fn one_founding_key_founds_a_network_of_one() {
    let (conductors, cells, mallory, founding) = setup_a_founded_network(1, 1, 1).await;
    let alice = &cells[0];
    let at = conductors.len() - 1;
    let dna = alice.cell_id().dna_hash().clone();

    let list0 = admin_list(
        &[(&conductors[0], &founding[0])],
        &dna,
        0,
        vec![alice.agent_pubkey().clone()],
        vec![],
        None,
    )
    .await;
    let list0 = publish_list(&conductors[0], alice, list0)
        .await
        .expect("the one founding key signs list 0");
    let seated = take_seat(&conductors[0], alice, &list0).await;
    assert!(seated.is_ok(), "Alice takes the seat it offers; got {seated:?}");

    let me = mallory.agent_pubkey().clone();
    let own_key = SweetAgents::one(conductors[at].keystore()).await;
    let forged = admin_list(&[(&conductors[at], &own_key)], &dna, 0, vec![me], vec![], None).await;
    refused(
        &publish_list(&conductors[at], &mallory, forged).await,
        "below its quorum: 0 valid, 1 needed",
        "a list 0 signed by a key of her own",
    );
}

/// On a network without founding keys there are no lists, and a seat is refused.
#[tokio::test(flavor = "multi_thread")]
async fn without_founding_keys_a_seat_is_refused() {
    let (conductors, _cells, mallory) = setup_agents_and_a_forger(1, false).await;
    let me = mallory.agent_pubkey().clone();
    let nowhere = ActionHash::from_raw_36(vec![0; 36]);
    refused(
        &forge_seat(&conductors, &mallory, &me, &nowhere).await,
        "has no founding keys",
        "a seat on a network without them",
    );
}
