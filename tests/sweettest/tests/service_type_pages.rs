//! The service type reads page (#633): newest listing first, a cursor on the link that
//! first listed it, and `next: None` only at the end.

use holochain::prelude::*;
use holochain::sweettest::*;
use requests_and_offers_sweettest::common::*;

/// The two kinds of listing, which the cases below read the same way.
const KINDS: [&str; 2] = ["request", "offer"];

struct Network {
  conductors: SweetConductorBatch,
  alice: SweetCell,
  bob: SweetCell,
  service_type: ActionHash,
}

async fn network() -> Network {
  let (conductors, alice, bob) = setup_two_agents_with_alice_as_progenitor().await;
  conductors[0]
    .call::<_, Record>(
      &alice.zome("users_organizations"),
      "create_user",
      sample_user("Alice"),
    )
    .await;
  await_consistency_s(15, [&alice, &bob]).await.unwrap();
  let links: Vec<Link> = conductors[0]
    .call(
      &alice.zome("users_organizations"),
      "get_agent_user",
      alice.agent_pubkey().clone(),
    )
    .await;
  let user = links[0].target.clone().into_action_hash().unwrap();
  accept_entity(&conductors[0], &alice, ENTITY_USERS, user).await;
  let service_type: Record = conductors[0]
    .call(
      &alice.zome("service_types"),
      "create_service_type",
      sample_service_type("Paged"),
    )
    .await;
  await_consistency_s(15, [&alice, &bob]).await.unwrap();
  let service_type = service_type.action_address().clone();
  Network {
    conductors,
    alice,
    bob,
    service_type,
  }
}

impl Network {
  async fn create(&self, kind: &str, title: &str) -> ActionHash {
    let zome = self.alice.zome(format!("{kind}s"));
    let record: Record = if kind == "request" {
      self.conductors[0]
        .call(
          &zome,
          "create_request",
          sample_request(title, self.service_type.clone()),
        )
        .await
    } else {
      self.conductors[0]
        .call(
          &zome,
          "create_offer",
          sample_offer(title, self.service_type.clone()),
        )
        .await
    };
    record.action_address().clone()
  }

  async fn edit(&self, kind: &str, original: &ActionHash, title: &str) -> ActionHash {
    let listing = if kind == "request" {
      serde_json::to_value(sample_request(title, self.service_type.clone()).request).unwrap()
    } else {
      serde_json::to_value(sample_offer(title, self.service_type.clone()).offer).unwrap()
    };
    let mut input = serde_json::json!({
        "original_action_hash": original,
        "previous_action_hash": original,
        "service_type_hash": self.service_type,
        "medium_of_exchange_hashes": []
    });
    input[format!("updated_{kind}")] = listing;
    let record: Record = self.conductors[0]
      .call(
        &self.alice.zome(format!("{kind}s")),
        format!("update_{kind}"),
        input,
      )
      .await;
    record.action_address().clone()
  }

  async fn archive(&self, kind: &str, listing: &ActionHash) {
    let _: bool = self.conductors[0]
      .call(
        &self.alice.zome(format!("{kind}s")),
        format!("archive_{kind}"),
        listing.clone(),
      )
      .await;
  }

  /// Bob's read, once he has everything Alice wrote.
  async fn read(&self, kind: &str, page: PageInput) -> ListedPage {
    await_consistency_s(15, [&self.alice, &self.bob])
      .await
      .unwrap();
    self.conductors[1]
      .call(
        &self.bob.zome("service_types"),
        format!("get_{kind}s_for_service_type"),
        ServiceTypePageInput {
          service_type_hash: self.service_type.clone(),
          page,
        },
      )
      .await
  }
}

fn first(limit: u16) -> PageInput {
  PageInput {
    limit: Some(limit),
    ..Default::default()
  }
}

fn originals(page: &ListedPage) -> Vec<ActionHash> {
  page
    .items
    .iter()
    .map(|listed| listed.original_action_hash.clone())
    .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_type_list_reads_past_its_first_page() {
  let net = network().await;
  for kind in KINDS {
    let a = net.create(kind, "A").await;
    let b = net.create(kind, "B").await;
    let c = net.create(kind, "C").await;

    let one = net.read(kind, first(2)).await;
    assert_eq!(
      originals(&one),
      vec![c, b],
      "{kind}: the two newest, newest first"
    );
    assert!(one.next.is_some(), "{kind}: there is more to read");

    let two = net
      .read(
        kind,
        PageInput {
          before: one.next,
          ..first(2)
        },
      )
      .await;
    assert_eq!(
      originals(&two),
      vec![a],
      "{kind}: the page after the cursor"
    );
    assert_eq!(two.next, None, "{kind}: nothing is left");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edited_listing_keeps_its_place_in_its_service_type_pages() {
  let net = network().await;
  for kind in KINDS {
    let a = net.create(kind, "A").await;
    let b = net.create(kind, "B").await;
    let c = net.create(kind, "C").await;
    let revision = net.edit(kind, &a, "A edited").await;

    let one = net.read(kind, first(2)).await;
    assert_eq!(
      originals(&one),
      vec![c, b],
      "{kind}: the edit did not bump A"
    );
    let two = net
      .read(
        kind,
        PageInput {
          before: one.next,
          ..first(2)
        },
      )
      .await;
    assert_eq!(
      originals(&two),
      vec![a],
      "{kind}: A is still last, under its original hash"
    );
    assert_eq!(
      two.items[0].item.action_address(),
      &revision,
      "{kind}: as its latest revision"
    );
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_passes_over_archived_listings_to_fill_itself() {
  let net = network().await;
  for kind in KINDS {
    let a = net.create(kind, "A").await;
    let b = net.create(kind, "B").await;
    let c = net.create(kind, "C").await;
    net.archive(kind, &b).await;

    let page = net.read(kind, first(2)).await;
    assert_eq!(
      originals(&page),
      vec![c, a],
      "{kind}: B is archived, so A fills the page"
    );
    assert_eq!(page.next, None, "{kind}: nothing is left");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_service_type_read_since_a_time_leaves_out_older_listings() {
  let net = network().await;
  for kind in KINDS {
    net.create(kind, "A").await;
    let b = net.create(kind, "B").await;
    let c = net.create(kind, "C").await;

    let all = net.read(kind, PageInput::default()).await;
    let since = Some(all.items[1].key.timestamp);
    let recent = net
      .read(
        kind,
        PageInput {
          since,
          ..Default::default()
        },
      )
      .await;
    assert_eq!(
      originals(&recent),
      vec![c, b],
      "{kind}: listed at or after B"
    );
    assert_eq!(recent.next, None, "{kind}: nothing newer is left");
  }
}
