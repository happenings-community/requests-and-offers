//! What Holochain leaves open for our reads, measured (#652).
//!
//! Paged reads lean on three things no documentation we read promises: the
//! order `get_links` returns, what breaks a tie between equal timestamps, and
//! whether a date in the future is refused. These cases pin what a running
//! conductor does. If one fails after a Holochain upgrade, the behaviour
//! changed: revisit the cursor and date rules before changing the test.
//!
//! A link's timestamp is its author's, and no zome call can choose it. So Bob,
//! the modified client, writes straight into his own source chain, and Alice
//! reads through the app's `get_all_users`, which is one `get_links` on the
//! `users` anchor. Alice is a peer: she validates what Bob publishes before she
//! holds it. Each written link repeats the anchor link his real profile made,
//! so the app's link rules have nothing new to judge.

use holochain::prelude::*;
use holochain::sweettest::*;
use holochain_state::source_chain::SourceChain;
use requests_and_offers_sweettest::common::*;
use std::time::Duration;

const LINKS: u64 = 8;

/// Alice (progenitor and administrator) and Bob, who has a profile and so one
/// link of his own on the `users` anchor, returned last.
async fn bob_on_the_users_anchor() -> (SweetConductorBatch, SweetCell, SweetCell, Link) {
  let (conductors, alice, bob) = setup_two_agents_with_alice_as_progenitor().await;

  for (conductor, cell, name) in [
    (&conductors[0], &alice, "Alice"),
    (&conductors[1], &bob, "Bob"),
  ] {
    let _: Record = conductor
      .call(
        &cell.zome("users_organizations"),
        "create_user",
        sample_user(name),
      )
      .await;
    await_consistency_s(30, [&alice, &bob]).await.unwrap();
  }

  let mut links = bobs_links(&conductors, &alice, &bob).await;
  assert_eq!(links.len(), 1, "Bob's profile puts one link on the anchor");
  (conductors, alice, bob, links.remove(0))
}

/// Bob's links on the `users` anchor, in the order Alice's `get_links` returns them.
async fn bobs_links(
  conductors: &SweetConductorBatch,
  alice: &SweetCell,
  bob: &SweetCell,
) -> Vec<Link> {
  let links: Vec<Link> = conductors[0]
    .call(&alice.zome("users_organizations"), "get_all_users", ())
    .await;
  links
    .into_iter()
    .filter(|link| &link.author == bob.agent_pubkey())
    .collect()
}

/// The time of the last action on Bob's chain.
async fn bobs_chain_head_time(conductors: &SweetConductorBatch, bob: &SweetCell) -> Timestamp {
  conductors[1]
    .raw_handle()
    .get_dht_store(bob.dna_hash())
    .unwrap()
    .as_read()
    .chain_head_for_author(bob.agent_pubkey())
    .await
    .unwrap()
    .expect("Bob has a chain")
    .timestamp
}

/// Write one copy of `like` per timestamp into Bob's chain, then publish them.
/// Returns the new links' hashes, in the order written.
async fn bob_writes_links(
  conductors: &SweetConductorBatch,
  bob: &SweetCell,
  like: &Link,
  timestamps: &[Timestamp],
) -> Vec<ActionHash> {
  let conductor = conductors[1].raw_handle();
  let store = conductor.get_dht_store(bob.dna_hash()).unwrap();
  let head = store
    .as_read()
    .chain_head_for_author(bob.agent_pubkey())
    .await
    .unwrap()
    .expect("Bob has a chain");
  let chain = SourceChain::new(store, conductors[1].keystore(), bob.agent_pubkey().clone())
    .await
    .unwrap();

  let (mut previous, mut seq) = (head.action, head.seq);
  let mut written = Vec::new();
  for timestamp in timestamps {
    seq += 1;
    let action = Action {
      header: ActionHeader {
        author: bob.agent_pubkey().clone(),
        timestamp: *timestamp,
        action_seq: seq,
        prev_action: Some(previous),
      },
      data: ActionData::CreateLink(CreateLinkData {
        base_address: like.base.clone(),
        target_address: like.target.clone(),
        zome_index: like.zome_index,
        link_type: like.link_type,
        tag: like.tag.clone(),
      }),
    };
    previous = chain
      .put_with_action(action, None, ChainTopOrdering::Strict)
      .await
      .unwrap();
    written.push(previous.clone());
  }
  chain.flush(vec![]).await.unwrap();

  conductor
    .get_cell_triggers(bob.cell_id())
    .await
    .unwrap()
    .publish_dht_ops
    .trigger(&"read_premises");
  written
}

/// Alice's verdict on one of the two ops a link action produces: `CreateLink`,
/// which puts it under its anchor, and `AgentActivity`, which puts it on Bob's
/// chain. Waits up to 30 seconds; `None` means she never judged it.
async fn alices_verdict(
  conductors: &SweetConductorBatch,
  alice: &SweetCell,
  action: &ActionHash,
  op_type: ChainOpType,
) -> Option<ValidationStatus> {
  let store = conductors[0]
    .raw_handle()
    .get_dht_store(alice.dna_hash())
    .unwrap();
  for _ in 0..300 {
    let verdict = store
      .as_read()
      .op_validation_status(action, op_type)
      .await
      .unwrap();
    if verdict.is_some() {
      return verdict;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
  }
  None
}

fn hashes(links: &[Link]) -> Vec<ActionHash> {
  links
    .iter()
    .map(|link| link.create_link_hash.clone())
    .collect()
}

fn sorted(mut hashes: Vec<ActionHash>) -> Vec<ActionHash> {
  hashes.sort();
  hashes
}

#[tokio::test(flavor = "multi_thread")]
async fn get_links_returns_distinct_timestamps_oldest_first() {
  let (conductors, alice, bob, profile_link) = bob_on_the_users_anchor().await;
  let head = bobs_chain_head_time(&conductors, &bob).await;
  let timestamps: Vec<Timestamp> = (1..=LINKS)
    .map(|n| (head + Duration::from_millis(n)).unwrap())
    .collect();

  let written = bob_writes_links(&conductors, &bob, &profile_link, &timestamps).await;
  await_consistency_s(30, [&alice, &bob]).await.unwrap();

  let oldest_first = [vec![profile_link.create_link_hash], written.clone()].concat();
  assert_ne!(
    sorted(written.clone()),
    written,
    "the case proves nothing if hash order happens to match time order: run it again"
  );
  assert_eq!(
    hashes(&bobs_links(&conductors, &alice, &bob).await),
    oldest_first,
    "get_links no longer returns links oldest first: a cursor on the link timestamp \
         must sort in the zome"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn get_links_returns_equal_timestamps_in_create_link_hash_order() {
  let (conductors, alice, bob, profile_link) = bob_on_the_users_anchor().await;
  let head = bobs_chain_head_time(&conductors, &bob).await;
  let same_time = (head + Duration::from_millis(1)).unwrap();

  let written = bob_writes_links(
    &conductors,
    &bob,
    &profile_link,
    &vec![same_time; LINKS as usize],
  )
  .await;
  await_consistency_s(30, [&alice, &bob]).await.unwrap();

  let tied: Vec<Link> = bobs_links(&conductors, &alice, &bob)
    .await
    .into_iter()
    .filter(|link| link.timestamp == same_time)
    .collect();
  assert_ne!(
    sorted(written.clone()),
    written,
    "the case proves nothing if the links were written in hash order: run it again"
  );
  assert_eq!(
    hashes(&tied),
    sorted(written),
    "links with equal timestamps no longer come back in create_link_hash order: \
         a cursor must sort the tie in the zome, not rely on get_links"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_dated_a_year_ahead_is_accepted_by_a_peer() {
  let (conductors, alice, bob, profile_link) = bob_on_the_users_anchor().await;
  let next_year = (Timestamp::now() + Duration::from_secs(365 * 24 * 60 * 60)).unwrap();

  let written = bob_writes_links(&conductors, &bob, &profile_link, &[next_year]).await;
  await_consistency_s(30, [&alice, &bob]).await.unwrap();

  assert_eq!(
    alices_verdict(&conductors, &alice, &written[0], ChainOpType::AgentActivity).await,
    Some(ValidationStatus::Valid),
    "system validation no longer accepts a date a year ahead: Holochain may now bound \
         future timestamps, so revisit the reader's own bound \
         (documentation/architecture/validation.md)"
  );
  assert!(
    bobs_links(&conductors, &alice, &bob)
      .await
      .iter()
      .any(|link| link.create_link_hash == written[0] && link.timestamp == next_year),
    "get_links no longer lists a link dated a year ahead"
  );
}

/// The control for the case above: the same write, dated the other way. The
/// date rule runs only where a peer judges Bob's chain, not where it judges the
/// link, so the link is refused as chain activity and still listed.
#[tokio::test(flavor = "multi_thread")]
async fn a_backdated_link_is_refused_on_the_chain_but_still_listed() {
  let (conductors, alice, bob, profile_link) = bob_on_the_users_anchor().await;
  let head = bobs_chain_head_time(&conductors, &bob).await;
  let before_head = (head - Duration::from_secs(1)).unwrap();

  let written = bob_writes_links(&conductors, &bob, &profile_link, &[before_head]).await;

  assert_eq!(
    alices_verdict(&conductors, &alice, &written[0], ChainOpType::AgentActivity).await,
    Some(ValidationStatus::Rejected),
    "Alice should refuse, as chain activity, an action dated before the one it follows"
  );
  assert_eq!(
    alices_verdict(&conductors, &alice, &written[0], ChainOpType::CreateLink).await,
    Some(ValidationStatus::Valid),
    "the link op of a backdated action is now refused too: Holochain checks the date \
         there, so update documentation/architecture/validation.md"
  );
  assert!(
    hashes(&bobs_links(&conductors, &alice, &bob).await).contains(&written[0]),
    "get_links no longer lists a backdated link: update documentation/architecture/validation.md"
  );
}
