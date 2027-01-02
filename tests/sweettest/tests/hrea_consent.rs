//! Does hREA ask both parties before it records what they promised or did? (#190)
//!
//! It does not. These cases pin what the bundled hREA DNA (`workdir/hrea.dna`, the
//! release pinned in `scripts/download-hrea.ts`) does when one member writes a
//! commitment or an economic event that involves the other, who takes no part.
//! Consent is therefore kept by R&O's own `exchanges` record, not by hREA.
//!
//! They call the `hrea` coordinator zome directly. The GraphQL layer above it would
//! hide a validation refusal behind its own error.
//!
//! **Reading a red test here.** These describe a dependency, so after an hREA bump a
//! red case usually means hREA changed its rules, not that R&O broke. If a write that
//! was accepted is now refused, hREA has started to enforce something: read the reason
//! it gives, then update the case and `EXCHANGE_RECORD.md` section 9.
//!
//! An accepted write is read back from Bob's conductor with Alice's shut down, so the
//! answer comes from what Bob's own node validated and kept.

use holochain::conductor::api::error::ConductorApiResult;
use holochain::prelude::*;
use holochain::sweettest::*;

const HREA_DNA_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../workdir/hrea.dna");

// ---------------------------------------------------------------------------
// The fields these cases set. hREA reads every optional field left out as absent.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ReaAgent {
    name: String,
    agent_type: String,
}
holochain_serialized_bytes::holochain_serial!(ReaAgent);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ReaAgreement {
    name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct ReaCommitment {
    rea_action: Option<String>,
    provider: Option<ActionHash>,
    receiver: Option<ActionHash>,
    clause_of: Option<ActionHash>,
    finished: Option<bool>,
}
holochain_serialized_bytes::holochain_serial!(ReaCommitment);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct ReaEconomicEvent {
    rea_action: String,
    provider: Option<ActionHash>,
    receiver: Option<ActionHash>,
    fulfills: Option<Vec<ActionHash>>,
}
holochain_serialized_bytes::holochain_serial!(ReaEconomicEvent);

#[derive(Debug, Serialize, Deserialize)]
struct CreateEventInput {
    event: ReaEconomicEvent,
}

#[derive(Debug, Serialize, Deserialize)]
struct CreateEventOutput {
    event: Record,
}

#[derive(Debug, Serialize, Deserialize)]
struct UpdateInput<Entry> {
    revision_id: ActionHash,
    entry: Entry,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ReaAgentChanges {
    name: Option<String>,
}

// ---------------------------------------------------------------------------
// Setup
// ---------------------------------------------------------------------------

/// Two members on one hREA network, each with the hREA agent they created themselves.
struct Network {
    conductors: SweetConductorBatch,
    alice: SweetCell,
    bob: SweetCell,
    alice_agent: ActionHash,
    bob_agent: ActionHash,
}

impl Network {
    async fn start() -> Self {
        let mut conductors =
            SweetConductorBatch::from_config_rendezvous(2, SweetConductorConfig::standard()).await;
        let dna = SweetDnaFile::from_bundle_with_overrides(
            std::path::Path::new(HREA_DNA_PATH),
            DnaModifiersOpt::<SerializedBytes>::default().with_network_seed(unique_network_seed()),
        )
        .await
        .unwrap_or_else(|error| {
            panic!(
                "Failed to load the hREA DNA at {HREA_DNA_PATH}: {error}\n\
                 Did you run `bun run download-hrea`?"
            )
        });
        let apps = conductors
            .setup_app("hrea", &[dna])
            .await
            .expect("Failed to install the hREA DNA");
        conductors.exchange_peer_info().await;
        let ((alice,), (bob,)) = apps.into_tuples();

        let alice_agent = create_agent(&conductors[0], &alice, "Alice", "Person").await;
        let bob_agent = create_agent(&conductors[1], &bob, "Bob", "Person").await;
        let network = Self { conductors, alice, bob, alice_agent, bob_agent };
        network.sync().await;
        network
    }

    async fn sync(&self) {
        await_consistency_s(60, [&self.alice, &self.bob])
            .await
            .expect("Alice's and Bob's conductors did not reach the same data in time");
    }

    async fn alice_calls<Input, Output>(&self, function: &str, input: Input) -> ConductorApiResult<Output>
    where
        Input: Serialize + std::fmt::Debug,
        Output: serde::de::DeserializeOwned + std::fmt::Debug,
    {
        self.conductors[0]
            .call_fallible(&self.alice.zome("hrea"), function, input)
            .await
    }

    async fn bob_calls<Input, Output>(&self, function: &str, input: Input) -> ConductorApiResult<Output>
    where
        Input: Serialize + std::fmt::Debug,
        Output: serde::de::DeserializeOwned + std::fmt::Debug,
    {
        self.conductors[1]
            .call_fallible(&self.bob.zome("hrea"), function, input)
            .await
    }

    async fn alice_creates_event(&self, event: ReaEconomicEvent) -> ConductorApiResult<Record> {
        self.alice_calls("create_rea_economic_event", CreateEventInput { event })
            .await
            .map(|output: CreateEventOutput| output.event)
    }

    /// Bob's own promise, written by Bob: he will work for Alice.
    async fn bob_commits_to_work_for_alice(&self) -> ActionHash {
        let commitment = commitment("work", &self.bob_agent, &self.alice_agent);
        let record: Record = accepted(
            self.bob_calls("create_rea_commitment", commitment).await,
            "Bob's own commitment",
        );
        self.sync().await;
        hash_of(&record)
    }

    /// Waits until Bob has Alice's writes, then takes Alice offline, so that whatever
    /// Bob reads next comes from his own node.
    async fn leave_bob_alone(&mut self) {
        self.sync().await;
        self.conductors[0].shutdown().await;
    }

    /// The record of an entry as Bob's node holds it, or `None` once it is deleted.
    async fn bob_reads(&self, function: &str, hash: &ActionHash) -> Option<Record> {
        self.bob_calls(function, hash.clone())
            .await
            .unwrap_or_else(|error| panic!("Bob could not call {function}: {error:?}"))
    }

    /// Checks that Bob's node, alone, holds `written` and names Alice as its author.
    async fn assert_bob_holds_alices_write(&self, function: &str, written: &Record) {
        let held = self.bob_reads(function, &hash_of(written)).await.unwrap_or_else(|| {
            panic!("Bob's node does not hold Alice's write, so it may have refused it")
        });
        assert_eq!(
            held.action().author(),
            self.alice.agent_pubkey(),
            "the record should be signed by Alice, who wrote it alone"
        );
        assert_eq!(held.entry(), written.entry(), "Bob should hold exactly what Alice wrote");
    }
}

/// A network of each test's own, so it never meets another test's conductors.
fn unique_network_seed() -> String {
    let nanoseconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock before epoch")
        .as_nanos();
    format!("hrea-consent-{nanoseconds}-{:?}", std::thread::current().id())
}

async fn create_agent(
    conductor: &SweetConductor,
    cell: &SweetCell,
    name: &str,
    agent_type: &str,
) -> ActionHash {
    let agent = ReaAgent { name: name.to_string(), agent_type: agent_type.to_string() };
    let record: Record = conductor.call(&cell.zome("hrea"), "create_rea_agent", agent).await;
    hash_of(&record)
}

fn commitment(action: &str, provider: &ActionHash, receiver: &ActionHash) -> ReaCommitment {
    ReaCommitment {
        rea_action: Some(action.to_string()),
        provider: Some(provider.clone()),
        receiver: Some(receiver.clone()),
        ..Default::default()
    }
}

fn event(action: &str, provider: &ActionHash, receiver: &ActionHash) -> ReaEconomicEvent {
    ReaEconomicEvent {
        rea_action: action.to_string(),
        provider: Some(provider.clone()),
        receiver: Some(receiver.clone()),
        ..Default::default()
    }
}

fn hash_of(record: &Record) -> ActionHash {
    record.action_address().clone()
}

/// The write went through; otherwise the failure shows the reason hREA gave.
fn accepted<Output>(result: ConductorApiResult<Output>, what: &str) -> Output {
    result.unwrap_or_else(|error| {
        panic!("hREA used to accept {what} and now refuses it. Its reason: {error:?}")
    })
}

/// Validation refused the write, and for this reason: a call that failed for any
/// other cause (a wrong payload, a dead conductor) does not count.
fn refused<Output: std::fmt::Debug>(result: ConductorApiResult<Output>, what: &str, reason: &str) {
    match result {
        Ok(written) => panic!("hREA used to refuse {what} and now accepts it: {written:?}"),
        Err(error) => {
            let message = format!("{error:?}");
            assert!(
                message.contains("InvalidCommit") && message.contains(reason),
                "{what} should be refused by validation with \"{reason}\", but failed with: {message}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// One party writes alone
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn alice_can_record_a_commitment_that_bob_never_made() {
    let mut network = Network::start().await;

    let promise = commitment("work", &network.bob_agent, &network.alice_agent);
    let written: Record = accepted(
        network.alice_calls("create_rea_commitment", promise).await,
        "a commitment by Alice that names Bob as provider",
    );

    network.leave_bob_alone().await;
    network.assert_bob_holds_alices_write("get_latest_rea_commitment", &written).await;

    let listed_under_bob: Vec<Link> = network
        .bob_calls("get_rea_commitments_for_rea_agent", network.bob_agent.clone())
        .await
        .expect("Bob could not list his commitments");
    let listed: Vec<Option<ActionHash>> =
        listed_under_bob.into_iter().map(|link| link.target.into_action_hash()).collect();
    assert_eq!(
        listed,
        vec![Some(hash_of(&written))],
        "hREA should list Alice's record among the commitments Bob provides"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn alice_can_record_an_event_that_bob_never_confirmed() {
    let mut network = Network::start().await;

    let delivery = event("transfer", &network.bob_agent, &network.alice_agent);
    let written = accepted(
        network.alice_creates_event(delivery).await,
        "an economic event by Alice that names Bob as provider",
    );

    network.leave_bob_alone().await;
    network.assert_bob_holds_alices_write("get_latest_rea_economic_event", &written).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn alice_can_record_that_bob_fulfilled_his_own_commitment() {
    let mut network = Network::start().await;
    let bobs_commitment = network.bob_commits_to_work_for_alice().await;

    let work_done = ReaEconomicEvent {
        fulfills: Some(vec![bobs_commitment.clone()]),
        ..event("work", &network.bob_agent, &network.alice_agent)
    };
    let written = accepted(
        network.alice_creates_event(work_done).await,
        "an event by Alice saying Bob fulfilled his commitment",
    );

    network.leave_bob_alone().await;
    let fulfilling: Vec<Link> = network
        .bob_calls("get_fulfilling_economic_events_for_commitment", bobs_commitment)
        .await
        .expect("Bob could not list what fulfils his commitment");
    let fulfilled_by: Vec<(Option<ActionHash>, AgentPubKey)> = fulfilling
        .into_iter()
        .map(|link| (link.target.into_action_hash(), link.author))
        .collect();
    assert_eq!(
        fulfilled_by,
        vec![(Some(hash_of(&written)), network.alice.agent_pubkey().clone())],
        "Bob's commitment should show as fulfilled, on Alice's word alone"
    );
}

/// A member may also write for two parties when they are neither. Recording for an
/// organisation needs this, so hREA cannot simply require the author to be a party.
#[tokio::test(flavor = "multi_thread")]
async fn alice_can_record_a_commitment_between_two_others() {
    let mut network = Network::start().await;
    let bobs_organisation =
        create_agent(&network.conductors[1], &network.bob, "Bob's garden", "Organization").await;
    network.sync().await;

    let promise = commitment("transfer", &network.bob_agent, &bobs_organisation);
    let written: Record = accepted(
        network.alice_calls("create_rea_commitment", promise).await,
        "a commitment by Alice between two agents that are not hers",
    );

    network.leave_bob_alone().await;
    network.assert_bob_holds_alices_write("get_latest_rea_commitment", &written).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn alice_can_write_both_halves_of_an_exchange() {
    let mut network = Network::start().await;
    let agreement: Record = accepted(
        network
            .alice_calls(
                "create_rea_agreement",
                ReaAgreement { name: Some("Work for a transfer".to_string()) },
            )
            .await,
        "an agreement by Alice",
    );

    let bobs_half = ReaCommitment {
        clause_of: Some(hash_of(&agreement)),
        ..commitment("work", &network.bob_agent, &network.alice_agent)
    };
    let alices_half = ReaCommitment {
        clause_of: Some(hash_of(&agreement)),
        ..commitment("transfer", &network.alice_agent, &network.bob_agent)
    };
    let bobs_half: Record = accepted(
        network.alice_calls("create_rea_commitment", bobs_half).await,
        "Bob's half of an exchange, written by Alice",
    );
    let alices_half: Record = accepted(
        network.alice_calls("create_rea_commitment", alices_half).await,
        "Alice's half of an exchange, written by Alice",
    );

    network.leave_bob_alone().await;
    // Both records carry the same author: that is the only trace that one side wrote both.
    network.assert_bob_holds_alices_write("get_latest_rea_commitment", &bobs_half).await;
    network.assert_bob_holds_alices_write("get_latest_rea_commitment", &alices_half).await;
}

// ---------------------------------------------------------------------------
// One agent on both sides
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_commitment_from_alice_to_herself_is_accepted() {
    let mut network = Network::start().await;

    let to_herself = commitment("transfer", &network.alice_agent, &network.alice_agent);
    let written: Record = accepted(
        network.alice_calls("create_rea_commitment", to_herself).await,
        "a commitment with the same provider and receiver",
    );

    network.leave_bob_alone().await;
    network.assert_bob_holds_alices_write("get_latest_rea_commitment", &written).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_event_from_alice_to_herself_is_accepted() {
    let mut network = Network::start().await;

    let to_herself = event("transfer", &network.alice_agent, &network.alice_agent);
    let written = accepted(
        network.alice_creates_event(to_herself).await,
        "an economic event with the same provider and receiver",
    );

    network.leave_bob_alone().await;
    network.assert_bob_holds_alices_write("get_latest_rea_economic_event", &written).await;
}

// ---------------------------------------------------------------------------
// One party changes what the other wrote
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn alice_can_mark_bobs_commitment_finished() {
    let mut network = Network::start().await;
    let bobs_commitment = network.bob_commits_to_work_for_alice().await;

    let finished = UpdateInput {
        revision_id: bobs_commitment.clone(),
        entry: ReaCommitment { finished: Some(true), ..Default::default() },
    };
    let _: Record = accepted(
        network.alice_calls("update_rea_commitment", finished).await,
        "an update by Alice of the commitment Bob wrote",
    );

    network.leave_bob_alone().await;
    let latest = network
        .bob_reads("get_latest_rea_commitment", &bobs_commitment)
        .await
        .expect("Bob's commitment should still be there");
    let content: ReaCommitment = latest.entry().to_app_option().unwrap().expect("an entry");
    assert_eq!(content.finished, Some(true), "Bob's commitment should read as finished");
    assert_eq!(
        latest.action().author(),
        network.alice.agent_pubkey(),
        "the latest version should be the one Alice signed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn alice_can_delete_bobs_commitment() {
    let mut network = Network::start().await;
    let bobs_commitment = network.bob_commits_to_work_for_alice().await;
    assert!(
        network.bob_reads("get_latest_rea_commitment", &bobs_commitment).await.is_some(),
        "Bob's commitment should be readable before Alice deletes it"
    );

    let _: ActionHash = accepted(
        network.alice_calls("delete_rea_commitment", bobs_commitment.clone()).await,
        "a delete by Alice of the commitment Bob wrote",
    );

    network.leave_bob_alone().await;
    assert!(
        network.bob_reads("get_latest_rea_commitment", &bobs_commitment).await.is_none(),
        "Bob's commitment should be gone for Bob too"
    );
}

/// The parties themselves are open to edits too. An hREA agent has no field for a
/// member's key, and any member may change one, whoever created it.
#[tokio::test(flavor = "multi_thread")]
async fn alice_can_rename_bobs_hrea_agent() {
    let mut network = Network::start().await;

    let renamed = UpdateInput {
        revision_id: network.bob_agent.clone(),
        entry: ReaAgentChanges { name: Some("Not Bob".to_string()) },
    };
    let _: Record = accepted(
        network.alice_calls("update_rea_agent", renamed).await,
        "an update by Alice of the hREA agent Bob created",
    );

    network.leave_bob_alone().await;
    let latest = network
        .bob_reads("get_latest_rea_agent", &network.bob_agent)
        .await
        .expect("Bob's hREA agent should still be there");
    let content: ReaAgent = latest.entry().to_app_option().unwrap().expect("an entry");
    assert_eq!(content.name, "Not Bob", "Bob should see the name Alice gave his agent");
}

// ---------------------------------------------------------------------------
// What hREA does refuse. Neither rule is about who is writing.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn the_parties_of_a_commitment_cannot_be_changed() {
    let network = Network::start().await;
    let bobs_commitment = network.bob_commits_to_work_for_alice().await;

    let new_provider = UpdateInput {
        revision_id: bobs_commitment,
        entry: ReaCommitment {
            provider: Some(network.alice_agent.clone()),
            ..Default::default()
        },
    };
    // Bob is the author here: even he cannot hand his promise to someone else.
    refused(
        network.bob_calls::<_, Record>("update_rea_commitment", new_provider).await,
        "changing the provider of a commitment",
        "Commitment provider cannot be changed after creation",
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transfer_event_must_name_both_parties() {
    let network = Network::start().await;

    let one_sided = ReaEconomicEvent {
        rea_action: "transfer".to_string(),
        provider: Some(network.alice_agent.clone()),
        ..Default::default()
    };
    refused(
        network.alice_creates_event(one_sided).await,
        "a transfer that names no receiver",
        "requires both provider and receiver",
    );
}
