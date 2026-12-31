//! Conductor setup helpers.
//!
//! These replace the TypeScript `runScenario` / `runScenarioWithTwoAgents`
//! helpers from `tests/src/requests_and_offers/utils.ts`.

use holochain::prelude::*;
use holochain::sweettest::*;
use serde::{Deserialize, Serialize};

/// Path to the compiled requests-and-offers DNA bundle.
/// Resolved relative to this crate's Cargo.toml.
pub const DNA_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../workdir/requests_and_offers.dna"
);

/// The hardcoded progenitor pubkey from workdir/happ.yaml.
///
/// Tests that require Alice to be the network progenitor should use
/// `setup_two_agents_with_alice_as_progenitor()` instead.
pub const HARDCODED_PROGENITOR_PUBKEY: &str =
    "uhCAkVNjcdnXfoExk87X1hKArKH43bZnAidlsSgqBqeGvFpOPiUCT";

/// DNA properties struct — mirrors `DnaProperties` from `utils/dna_properties.rs`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnaProperties {
    pub progenitor_pubkey: String,
}
// Required to call SerializedBytes::try_from(DnaProperties {...}).
holochain_serialized_bytes::holochain_serial!(DnaProperties);

/// DNA properties for dev-mode testing (no progenitor configured).
///
/// Uses `Option<String>` so `progenitor_pubkey` serializes as `null`, which
/// triggers the dev-mode bootstrap path in `create_user` and `add_administrator`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct DnaPropertiesNoProgenitor {
    pub progenitor_pubkey: Option<String>,
}
holochain_serialized_bytes::holochain_serial!(DnaPropertiesNoProgenitor);

/// Build a `SweetDnaFile` with the given progenitor pubkey embedded as a
/// DNA property modifier.
///
/// Uses `from_bundle_with_overrides` so each call also applies a fresh
/// network seed — tests run in isolation.
/// A network seed no other test in the same process will share. Every DNA
/// built with the same properties has the same hash and therefore the same
/// network, so parallel tests would otherwise gossip with and dial each
/// other's conductors; the seed keeps each test's pair on its own network.
fn unique_network_seed() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock before epoch")
        .as_nanos();
    format!("sweettest-{}-{:?}", nanos, std::thread::current().id())
}

async fn build_dna(progenitor_pubkey: impl Into<String>) -> DnaFile {
    let props = DnaProperties {
        progenitor_pubkey: progenitor_pubkey.into(),
    };
    let props_bytes = SerializedBytes::try_from(props)
        .expect("Failed to serialize DnaProperties");

    SweetDnaFile::from_bundle_with_overrides(
        std::path::Path::new(DNA_PATH),
        DnaModifiersOpt::default()
            .with_properties(props_bytes)
            .with_network_seed(unique_network_seed()),
    )
    .await
    .unwrap_or_else(|e| {
        panic!(
            "Failed to load requests-and-offers DNA bundle at {DNA_PATH}: {e}\n\
             Did you run `bun run build:happ`?"
        )
    })
}

/// Spin up two conductors, each with the requests-and-offers DNA installed.
///
/// Uses the hardcoded progenitor pubkey from `happ.yaml`. Suitable for all
/// tests that do not need Alice to be the network progenitor.
///
/// Returns `(conductors, cell_alice, cell_bob)`.
pub async fn setup_two_agents() -> (SweetConductorBatch, SweetCell, SweetCell) {
    let mut conductors =
        SweetConductorBatch::from_config_rendezvous(2, SweetConductorConfig::standard()).await;

    let dna = build_dna(HARDCODED_PROGENITOR_PUBKEY).await;

    let apps = conductors
        .setup_app("requests_and_offers", &[dna])
        .await
        .expect("Failed to install requests-and-offers app");

    conductors.exchange_peer_info().await;

    let ((cell_alice,), (cell_bob,)) = apps.into_tuples();
    (conductors, cell_alice, cell_bob)
}

/// Spin up three conductors, each with the requests-and-offers DNA installed.
///
/// Identical to `setup_two_agents` but with a third agent, for tests that need
/// to prove a fan-out property: that one call reaches more than one recipient,
/// rather than reaching the only recipient there was.
///
/// Returns `(conductors, cell_alice, cell_bob, cell_carol)`.
pub async fn setup_three_agents() -> (SweetConductorBatch, SweetCell, SweetCell, SweetCell) {
    let mut conductors =
        SweetConductorBatch::from_config_rendezvous(3, SweetConductorConfig::standard()).await;

    let dna = build_dna(HARDCODED_PROGENITOR_PUBKEY).await;

    let apps = conductors
        .setup_app("requests_and_offers", &[dna])
        .await
        .expect("Failed to install requests-and-offers app");

    conductors.exchange_peer_info().await;

    let ((cell_alice,), (cell_bob,), (cell_carol,)) = apps.into_tuples();
    (conductors, cell_alice, cell_bob, cell_carol)
}

/// Three conductors with Alice's `AgentPubKey` embedded as the progenitor.
///
/// The plain `setup_three_agents` uses the hardcoded progenitor key from `happ.yaml`,
/// which no conductor in the test holds, so nobody can accept a member. Any test that
/// needs three agents *and* accepted members wants this one.
///
/// Returns `(conductors, cell_alice, cell_bob, cell_carol)`.
pub async fn setup_three_agents_with_alice_as_progenitor() -> (
  SweetConductorBatch,
  SweetCell,
  SweetCell,
  SweetCell,
) {
  let mut conductors =
    SweetConductorBatch::from_config_rendezvous(3, SweetConductorConfig::standard()).await;

  let alice_key = SweetAgents::one(conductors[0].keystore()).await;
  let dna = build_dna(alice_key.to_string()).await;

  let alice_app = conductors[0]
    .setup_app_for_agent("requests_and_offers", alice_key, &[dna.clone()])
    .await
    .expect("Failed to install app for Alice");
  let bob_app = conductors[1]
    .setup_app("requests_and_offers", &[dna.clone()])
    .await
    .expect("Failed to install app for Bob");
  let carol_app = conductors[2]
    .setup_app("requests_and_offers", &[dna])
    .await
    .expect("Failed to install app for Carol");

  conductors.exchange_peer_info().await;

  let (cell_alice,) = alice_app.into_tuple();
  let (cell_bob,) = bob_app.into_tuple();
  let (cell_carol,) = carol_app.into_tuple();

  (conductors, cell_alice, cell_bob, cell_carol)
}

/// Build a `SweetDnaFile` with no progenitor pubkey (dev mode).
///
/// The resulting DNA has `progenitor_pubkey: null` in its properties: the
/// development mode, where nobody becomes administrator by creating a profile
/// and the first administrator claims the seat (`claim_first_administrator`, #600).
async fn build_dna_no_progenitor() -> DnaFile {
    let props = DnaPropertiesNoProgenitor {
        progenitor_pubkey: None,
    };
    let props_bytes = SerializedBytes::try_from(props)
        .expect("Failed to serialize DnaPropertiesNoProgenitor");

    SweetDnaFile::from_bundle_with_overrides(
        std::path::Path::new(DNA_PATH),
        DnaModifiersOpt::default()
            .with_properties(props_bytes)
            .with_network_seed(unique_network_seed()),
    )
    .await
    .unwrap_or_else(|e| {
        panic!(
            "Failed to load requests-and-offers DNA bundle at {DNA_PATH}: {e}\n\
             Did you run `bun run build:happ`?"
        )
    })
}

/// Spin up two conductors with no progenitor key configured in DNA properties.
///
/// Use this for tests that exercise the dev-mode bootstrap path: when
/// `progenitor_pubkey` is `null`, nobody is administrator until a user with a
/// profile calls `claim_first_administrator`. Neither Alice nor Bob is
/// designated as progenitor.
///
/// Returns `(conductors, cell_alice, cell_bob)`.
pub async fn setup_two_agents_no_progenitor_configured() -> (
    SweetConductorBatch,
    SweetCell,
    SweetCell,
) {
    let mut conductors =
        SweetConductorBatch::from_config_rendezvous(2, SweetConductorConfig::standard()).await;

    let dna = build_dna_no_progenitor().await;

    let apps = conductors
        .setup_app("requests_and_offers", &[dna])
        .await
        .expect("Failed to install requests-and-offers app");

    conductors.exchange_peer_info().await;

    let ((cell_alice,), (cell_bob,)) = apps.into_tuples();
    (conductors, cell_alice, cell_bob)
}

/// Accept an entity's status using an admin conductor's administration zome.
///
/// Fetches the current status record for the entity via
/// `get_latest_status_record_for_entity`, then calls `update_entity_status`
/// with an "accepted" status. The `admin_conductor` / `admin_cell` pair must
/// belong to an agent that is already registered as a network administrator.
///
/// # Panics
///
/// Panics if the entity has no status record yet (i.e. it was never
/// created through a zome call that initialises a status).
pub async fn accept_entity(
    admin_conductor: &SweetConductor,
    admin_cell: &SweetCell,
    entity: &str,
    entity_hash: ActionHash,
) {
    let status_record: Option<Record> = admin_conductor
        .call(
            &admin_cell.zome("administration"),
            "get_latest_status_record_for_entity",
            serde_json::json!({
                "entity": entity,
                "entity_original_action_hash": entity_hash
            }),
        )
        .await;

    let status_record =
        status_record.unwrap_or_else(|| panic!("No status record found for entity {entity}"));
    // Tests act as the app does: it offers Accept only for what is not accepted, and the
    // first administrator is accepted when seated, so nobody accepts their own profile.
    // Accepting what is already accepted proves nothing and hides a broken real path.
    let current = status_record
        .entry()
        .to_app_option::<super::mirrors::Status>()
        .ok()
        .flatten()
        .map(|status| status.status_type);
    assert_ne!(
        current.as_deref(),
        Some("accepted"),
        "{entity} {entity_hash} is already accepted: the app offers no Accept here, so a test must not do it"
    );
    let status_hash = status_record.signed_action.hashed.hash.clone();

    let _: Record = admin_conductor
        .call(
            &admin_cell.zome("administration"),
            "update_entity_status",
            serde_json::json!({
                "entity": entity,
                "entity_original_action_hash": entity_hash,
                "status_original_action_hash": status_hash,
                "status_previous_action_hash": status_hash,
                "new_status": {
                    "status_type": "accepted",
                    "reason": null,
                    "suspended_until": null
                }
            }),
        )
        .await;
}

/// Suspend an entity indefinitely, as an admin does in the app: a plain status update,
/// which is what the interface sends (`update_entity_status`), not the
/// `suspend_entity_indefinitely` extern it never calls.
pub async fn suspend_entity(
    admin_conductor: &SweetConductor,
    admin_cell: &SweetCell,
    entity: &str,
    entity_hash: ActionHash,
    reason: &str,
) {
    let status_record: Option<Record> = admin_conductor
        .call(
            &admin_cell.zome("administration"),
            "get_latest_status_record_for_entity",
            serde_json::json!({ "entity": entity, "entity_original_action_hash": entity_hash }),
        )
        .await;
    let status_hash = status_record
        .unwrap_or_else(|| panic!("no status record for {entity}, so it cannot be suspended"))
        .signed_action
        .hashed
        .hash
        .clone();
    let _: Record = admin_conductor
        .call(
            &admin_cell.zome("administration"),
            "update_entity_status",
            serde_json::json!({
                "entity": entity,
                "entity_original_action_hash": entity_hash,
                "status_original_action_hash": status_hash,
                "status_previous_action_hash": status_hash,
                "new_status": { "status_type": "suspended indefinitely", "reason": reason, "suspended_until": null }
            }),
        )
        .await;
}

/// Set an entity's status to rejected, as an admin.
///
/// Mirrors `accept_entity`, which only ever sets "accepted". Shared because both the
/// inbox and the role suites need a member who was accepted and no longer is.
pub async fn reject_entity(
    admin_conductor: &SweetConductor,
    admin_cell: &SweetCell,
    entity: &str,
    entity_hash: ActionHash,
    reason: &str,
) {
    let status_record: Option<Record> = admin_conductor
        .call(
            &admin_cell.zome("administration"),
            "get_latest_status_record_for_entity",
            serde_json::json!({
                "entity": entity,
                "entity_original_action_hash": entity_hash
            }),
        )
        .await;
    let status_hash = status_record
        .unwrap_or_else(|| panic!("no status record for {entity}, so it cannot be rejected"))
        .signed_action
        .hashed
        .hash
        .clone();

    let _: Record = admin_conductor
        .call(
            &admin_cell.zome("administration"),
            "update_entity_status",
            serde_json::json!({
                "entity": entity,
                "entity_original_action_hash": entity_hash,
                "status_original_action_hash": status_hash,
                "status_previous_action_hash": status_hash,
                "new_status": {
                    "status_type": "rejected",
                    "reason": reason,
                    "suspended_until": null
                }
            }),
        )
        .await;
}

/// Spin up two conductors where Alice's `AgentPubKey` is embedded as the
/// progenitor in the DNA properties.
///
/// Use this for tests that exercise progenitor-gated operations (e.g. initial
/// network administrator registration when progenitor check is enforced).
///
/// Returns `(conductors, cell_alice, cell_bob)`.
pub async fn setup_two_agents_with_alice_as_progenitor() -> (
    SweetConductorBatch,
    SweetCell,
    SweetCell,
) {
    // Conductors must exist before we can generate keys from their keystore.
    let mut conductors =
        SweetConductorBatch::from_config_rendezvous(2, SweetConductorConfig::standard()).await;

    // Generate Alice's key BEFORE installing the app so we can embed it.
    let alice_key = SweetAgents::one(conductors[0].keystore()).await;

    // Encode key as the hc-style base64url string with leading 'u'.
    let alice_key_str = alice_key.to_string();

    let dna = build_dna(alice_key_str).await;

    // Install for Alice using the pre-generated key.
    let alice_app = conductors[0]
        .setup_app_for_agent("requests_and_offers", alice_key, &[dna.clone()])
        .await
        .expect("Failed to install app for Alice");

    // Bob gets a freshly-generated key.
    let bob_app = conductors[1]
        .setup_app("requests_and_offers", &[dna])
        .await
        .expect("Failed to install app for Bob");

    conductors.exchange_peer_info().await;

    let (cell_alice,) = alice_app.into_tuple();
    let (cell_bob,) = bob_app.into_tuple();

    (conductors, cell_alice, cell_bob)
}

// ── A modified client ───────────────────────────────────────────────────────

/// Path to the compiled `forge` zome (`tests/forge`), built to wasm beside the
/// real zomes by `bun run build:zomes` and never packed into the DNA.
pub const FORGE_WASM_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/wasm32-unknown-unknown/release/forge.wasm"
);

/// The same DNA with the `forge` coordinator zome added beside the real ones.
///
/// Coordinator zomes are not part of the DNA hash, so this conductor joins the
/// same network as the others and its writes reach them, exactly as a modified
/// client's would. The forge zome depends on every integrity zome, so it may
/// write any of their types.
pub async fn with_forge(dna: &DnaFile) -> DnaFile {
    let code = std::fs::read(FORGE_WASM_PATH).unwrap_or_else(|e| {
        panic!(
            "Failed to read the forge zome at {FORGE_WASM_PATH}: {e}\n\
             Did you run `bun run build:zomes`?"
        )
    });
    let wasm = DnaWasm::from(code);
    let hashed = DnaWasmHashed::from_content(wasm.clone()).await;
    let dependencies: Vec<ZomeName> = dna
        .dna_def()
        .integrity_zomes
        .iter()
        .map(|(name, _)| name.clone())
        .collect();
    let def = CoordinatorZomeDef::from(ZomeDef::Wasm(WasmZomeDef::new(
        hashed.as_hash().clone(),
        Some(dependencies),
    )));
    let mut forged = dna.clone();
    forged
        .update_coordinators(vec![("forge".into(), def)], vec![wasm])
        .await
        .expect("the forge zome should attach to the DNA");
    forged
}

/// `real` conductors with the real app, and one more, Mallory, with the real
/// app plus the `forge` zome, all on one network. With `alice_is_progenitor`
/// the first real agent's key is the progenitor key in the DNA properties;
/// otherwise no key is configured, as in development.
///
/// Returns `(conductors, real_cells, mallory_cell)`; Mallory is the last
/// conductor.
pub async fn setup_agents_and_a_forger(
    real: usize,
    alice_is_progenitor: bool,
) -> (SweetConductorBatch, Vec<SweetCell>, SweetCell) {
    let mut conductors = SweetConductorBatch::from_config_rendezvous(
        real + 1,
        SweetConductorConfig::standard(),
    )
    .await;

    let (dna, alice_key) = if alice_is_progenitor {
        let alice_key = SweetAgents::one(conductors[0].keystore()).await;
        (build_dna(alice_key.to_string()).await, Some(alice_key))
    } else {
        (build_dna_no_progenitor().await, None)
    };
    let forged = with_forge(&dna).await;

    let mut cells = Vec::with_capacity(real);
    for i in 0..real {
        let app = match (&alice_key, i) {
            (Some(key), 0) => conductors[i]
                .setup_app_for_agent("requests_and_offers", key.clone(), &[dna.clone()])
                .await
                .expect("Failed to install app for Alice"),
            _ => conductors[i]
                .setup_app("requests_and_offers", &[dna.clone()])
                .await
                .expect("Failed to install app"),
        };
        let (cell,) = app.into_tuple();
        cells.push(cell);
    }
    let mallory_app = conductors[real]
        .setup_app("requests_and_offers", &[forged])
        .await
        .expect("Failed to install the forged app for Mallory");
    let (mallory,) = mallory_app.into_tuple();

    conductors.exchange_peer_info().await;
    (conductors, cells, mallory)
}

/// An approved service type, written by `admin` (an administrator, such as the
/// progenitor): a listing must name one (#256), and an administrator's own
/// service types land approved.
pub async fn a_service_type(conductor: &SweetConductor, admin: &SweetCell, name: &str) -> ActionHash {
    let record: Record = conductor
        .call(&admin.zome("service_types"), "create_service_type", crate::common::sample_service_type(name))
        .await;
    record.action_address().clone()
}

/// Path to the test-only `exchanges_probe` zome, built by `bun run build:zomes`
/// with the other zomes but never packed into the DNA.
pub const EXCHANGES_PROBE_WASM_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/wasm32-unknown-unknown/release/exchanges_probe.wasm"
);

/// The DNA with the test-only `exchanges_probe` coordinator added.
///
/// A coordinator zome is not part of the DNA hash, so the integrity zomes and
/// their validation are exactly the shipped ones; the probe only adds a way to
/// hand them raw writes.
pub async fn with_exchanges_probe(mut dna: DnaFile) -> DnaFile {
    let bytes = std::fs::read(EXCHANGES_PROBE_WASM_PATH).unwrap_or_else(|e| {
        panic!(
            "Failed to read the exchanges probe zome at {EXCHANGES_PROBE_WASM_PATH}: {e}\n\
             Did you run `bun run build:happ`?"
        )
    });
    let wasm = DnaWasm::from(bytes);
    let wasm_hash = DnaWasmHashed::from_content(wasm.clone()).await.into_hash();
    let def = CoordinatorZomeDef::from(ZomeDef::Wasm(WasmZomeDef {
        wasm_hash,
        dependencies: vec!["exchanges_integrity".into()],
    }));
    dna.update_coordinators(vec![("exchanges_probe".into(), def)], vec![wasm])
        .await
        .expect("Failed to add the exchanges probe zome");
    dna
}

/// `n` conductors with Alice (the first) as progenitor, optionally with the
/// test-only exchanges probe zome. Returns `(conductors, cells)`, Alice first.
pub async fn setup_agents_with_alice_as_progenitor(
    n: usize,
    probe: bool,
) -> (SweetConductorBatch, Vec<SweetCell>) {
    let mut conductors =
        SweetConductorBatch::from_config_rendezvous(n, SweetConductorConfig::standard()).await;
    let alice_key = SweetAgents::one(conductors[0].keystore()).await;
    let mut dna = build_dna(alice_key.to_string()).await;
    if probe {
        dna = with_exchanges_probe(dna).await;
    }

    let mut cells = Vec::with_capacity(n);
    let alice_app = conductors[0]
        .setup_app_for_agent("requests_and_offers", alice_key, &[dna.clone()])
        .await
        .expect("Failed to install app for Alice");
    let (alice,) = alice_app.into_tuple();
    cells.push(alice);
    for i in 1..n {
        let app = conductors[i]
            .setup_app("requests_and_offers", &[dna.clone()])
            .await
            .expect("Failed to install app");
        let (cell,) = app.into_tuple();
        cells.push(cell);
    }
    conductors.exchange_peer_info().await;
    (conductors, cells)
}

/// Path to the test-only `users_probe` zome, built by `bun run build:zomes`
/// with the other zomes but never packed into the DNA.
pub const USERS_PROBE_WASM_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/wasm32-unknown-unknown/release/users_probe.wasm"
);

/// The DNA with the test-only `users_probe` coordinator added. Like
/// [`with_exchanges_probe`], it leaves the integrity zomes and the DNA hash
/// exactly as shipped.
pub async fn with_users_probe(mut dna: DnaFile) -> DnaFile {
    let bytes = std::fs::read(USERS_PROBE_WASM_PATH).unwrap_or_else(|e| {
        panic!(
            "Failed to read the users probe zome at {USERS_PROBE_WASM_PATH}: {e}\n\
             Did you run `bun run build:happ`?"
        )
    });
    let wasm = DnaWasm::from(bytes);
    let wasm_hash = DnaWasmHashed::from_content(wasm.clone()).await.into_hash();
    let def = CoordinatorZomeDef::from(ZomeDef::Wasm(WasmZomeDef {
        wasm_hash,
        dependencies: vec!["users_organizations_integrity".into()],
    }));
    dna.update_coordinators(vec![("users_probe".into(), def)], vec![wasm])
        .await
        .expect("Failed to add the users probe zome");
    dna
}

/// Two conductors, Alice as progenitor, with the test-only users probe zome.
pub async fn setup_two_agents_with_users_probe() -> (SweetConductorBatch, SweetCell, SweetCell) {
    let mut conductors =
        SweetConductorBatch::from_config_rendezvous(2, SweetConductorConfig::standard()).await;
    let alice_key = SweetAgents::one(conductors[0].keystore()).await;
    let dna = with_users_probe(build_dna(alice_key.to_string()).await).await;
    let alice_app = conductors[0]
        .setup_app_for_agent("requests_and_offers", alice_key, &[dna.clone()])
        .await
        .expect("Failed to install app for Alice");
    let bob_app = conductors[1]
        .setup_app("requests_and_offers", &[dna])
        .await
        .expect("Failed to install app for Bob");
    conductors.exchange_peer_info().await;
    let (alice,) = alice_app.into_tuple();
    let (bob,) = bob_app.into_tuple();
    (conductors, alice, bob)
}

/// On a network with no progenitor key, makes `cell`'s agent, who has a profile,
/// the first administrator when the seat is open (`claim_first_administrator`,
/// #600). Does nothing on a keyed network, where the progenitor holds the seat
/// from its profile.
pub async fn claim_first_administrator_if_open(conductor: &SweetConductor, cell: &SweetCell) {
    let open: bool = conductor
        .call(&cell.zome("users_organizations"), "can_claim_first_administrator", ())
        .await;
    if open {
        let _: bool = conductor
            .call(&cell.zome("users_organizations"), "claim_first_administrator", ())
            .await;
    }
}

/// The decision that approved a service type, as a listing names it (#257).
pub async fn approval_of(conductor: &SweetConductor, cell: &SweetCell, service_type: &ActionHash) -> ActionHash {
    let approval: Option<ActionHash> = conductor
        .call(&cell.zome("service_types"), "get_service_type_approval", service_type.clone())
        .await;
    approval.expect("the service type should be approved")
}

/// An approved medium of exchange, written by `admin`: an administrator's own
/// mediums land approved.
pub async fn a_medium(conductor: &SweetConductor, admin: &SweetCell, code: &str, name: &str) -> ActionHash {
    // A base medium, as the seeder writes Free/Pay it Forward and Service Exchange: an
    // agreement's gift needs one (#234). `a_currency` writes a currency.
    a_medium_of_type(conductor, admin, code, name, "base").await
}

/// A currency medium of exchange, created approved by an administrator.
pub async fn a_currency(conductor: &SweetConductor, admin: &SweetCell, code: &str, name: &str) -> ActionHash {
    a_medium_of_type(conductor, admin, code, name, "currency").await
}

async fn a_medium_of_type(conductor: &SweetConductor, admin: &SweetCell, code: &str, name: &str, exchange_type: &str) -> ActionHash {
    let mut input = crate::common::sample_medium_of_exchange(code, name);
    input.medium_of_exchange.exchange_type = exchange_type.to_string();
    let record: Record = conductor
        .call(&admin.zome("mediums_of_exchange"), "create_medium_of_exchange", input)
        .await;
    record.action_address().clone()
}

/// The decision that approved a medium of exchange, as a listing names it.
pub async fn medium_approval_of(conductor: &SweetConductor, cell: &SweetCell, medium: &ActionHash) -> ActionHash {
    let approval: Option<ActionHash> = conductor
        .call(&cell.zome("mediums_of_exchange"), "get_medium_of_exchange_approval", medium.clone())
        .await;
    approval.expect("the medium of exchange should be approved")
}

/// Consent (ruling 46): `inviter` calls an invite function (`invite_member_to_organization`,
/// `invite_coordinator_to_organization`, or administration's `invite`), the invitation
/// reaches `invitee`, and `invitee` accepts it. Returns the invitation's hash.
pub async fn invite_and_accept(
    inviter: (&SweetConductor, &SweetCell),
    zome: &str,
    function: &str,
    input: serde_json::Value,
    invitee: (&SweetConductor, &SweetCell),
    peers: &[&SweetCell],
) -> ActionHash {
    let invitation: ActionHash = inviter.0.call(&inviter.1.zome(zome), function, input).await;
    await_consistency_s(30, peers.iter().copied()).await.unwrap();
    let accepted: bool = invitee
        .0
        .call(&invitee.1.zome("administration"), "accept_invitation", invitation.clone())
        .await;
    assert!(accepted, "the invitation should be accepted");
    await_consistency_s(30, peers.iter().copied()).await.unwrap();
    invitation
}

/// Makes another administrator by invitation: `admin` invites the person whose User
/// record is `user`, and they accept on `invitee`.
pub async fn invite_administrator(
    admin: (&SweetConductor, &SweetCell),
    user: &ActionHash,
    invitee: (&SweetConductor, &SweetCell),
    peers: &[&SweetCell],
) -> ActionHash {
    invite_and_accept(
        admin,
        "administration",
        "invite",
        serde_json::json!({ "invitee": user, "offer": { "Role": { "role": "admin", "scope": null } } }),
        invitee,
        peers,
    )
    .await
}
