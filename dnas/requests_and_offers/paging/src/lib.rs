//! Reading a list of index links by pages (#626 decision 1, #632 decision 5).
//!
//! A page is read newest first. Its cursor is the key of the last index link examined,
//! so a page can be short, or empty, and still have a `next`: only `None` is the end.

use std::collections::HashMap;

use hdk::prelude::*;

const DEFAULT_LIMIT: u16 = 20;
const MAX_LIMIT: u16 = 100;
/// How many index entries one read examines before returning what it has.
const MAX_EXAMINED: usize = 100;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PageInput {
  /// How many items, clamped to 1..=100. Default 20.
  #[serde(default)]
  pub limit: Option<u16>,
  /// The `next` of the previous page; `None` for the first.
  #[serde(default)]
  pub before: Option<PageKey>,
  /// Only items whose index link is dated at or after this.
  #[serde(default)]
  pub since: Option<Timestamp>,
}

/// Compared field by field; a list is read from the greatest key down.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct PageKey {
  /// The bucket's week; 0 for a list on a single anchor.
  pub week: u32,
  pub timestamp: Timestamp,
  pub create_link_hash: ActionHash,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PageItem<T> {
  pub key: PageKey,
  pub original_action_hash: ActionHash,
  pub item: T,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Page<T> {
  pub items: Vec<PageItem<T>>,
  /// Where the next page starts; `None` when nothing is left.
  pub next: Option<PageKey>,
}

/// One listed item, however many links name it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexEntry {
  /// The key of the oldest link naming the item, so linking it again never moves it.
  pub key: PageKey,
  pub original_action_hash: ActionHash,
  /// Every revision the links point at.
  pub linked: Vec<ActionHash>,
}

/// What the zome that owns the listings is asked to page.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ListedInput {
  pub entries: Vec<IndexEntry>,
  pub page: PageInput,
}

/// Groups `(timestamp, create_link_hash, target)` links by the item they name, newest first.
pub fn index_entries(
  links: impl IntoIterator<Item = (Timestamp, ActionHash, ActionHash)>,
  mut original_of: impl FnMut(ActionHash) -> ActionHash,
) -> Vec<IndexEntry> {
  let mut entries: HashMap<ActionHash, IndexEntry> = HashMap::new();
  for (timestamp, create_link_hash, target) in links {
    let original = original_of(target.clone());
    let key = PageKey {
      week: 0,
      timestamp,
      create_link_hash,
    };
    let entry = entries
      .entry(original.clone())
      .or_insert_with(|| IndexEntry {
        key: key.clone(),
        original_action_hash: original,
        linked: Vec::new(),
      });
    entry.key = entry.key.clone().min(key);
    entry.linked.push(target);
  }
  let mut entries: Vec<IndexEntry> = entries.into_values().collect();
  entries.sort_by(|a, b| b.key.cmp(&a.key));
  entries
}

/// Reads one page of `entries`, which are newest first. `resolve` answers each entry of a
/// batch, in order, with what the list shows, or `None` to leave it out.
pub fn read_page<T>(
  entries: Vec<IndexEntry>,
  input: &PageInput,
  mut resolve: impl FnMut(&[IndexEntry]) -> ExternResult<Vec<Option<T>>>,
) -> ExternResult<Page<T>> {
  let limit = usize::from(input.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT));
  let entries: Vec<IndexEntry> = entries
    .into_iter()
    .filter(|entry| {
      input
        .before
        .as_ref()
        .is_none_or(|before| entry.key < *before)
    })
    .filter(|entry| input.since.is_none_or(|since| entry.key.timestamp >= since))
    .collect();

  let mut items = Vec::new();
  let mut examined = 0;
  while items.len() < limit && examined < entries.len().min(MAX_EXAMINED) {
    // Never more than the page still needs, so `next` is the last link examined.
    let end = (examined + limit - items.len()).min(entries.len().min(MAX_EXAMINED));
    let batch = &entries[examined..end];
    items.extend(
      batch
        .iter()
        .zip(resolve(batch)?)
        .filter_map(|(entry, item)| {
          item.map(|item| PageItem {
            key: entry.key.clone(),
            original_action_hash: entry.original_action_hash.clone(),
            item,
          })
        }),
    );
    examined = end;
  }

  let next = (examined < entries.len()).then(|| entries[examined - 1].key.clone());
  Ok(Page { items, next })
}

#[cfg(test)]
mod tests {
  use super::*;

  fn hash(n: u16) -> ActionHash {
    let mut bytes = [0; 36];
    bytes[..2].copy_from_slice(&n.to_be_bytes());
    ActionHash::from_raw_36(bytes.to_vec())
  }

  /// One link per item; item `n` was listed at time `n`.
  fn listed(count: u16) -> Vec<IndexEntry> {
    index_entries(
      (1..=count).map(|n| (Timestamp(n.into()), hash(n), hash(n))),
      |target| target,
    )
  }

  fn read(count: u16, input: PageInput, shows: impl Fn(&IndexEntry) -> bool) -> Page<i64> {
    read_page(listed(count), &input, |batch| {
      Ok(
        batch
          .iter()
          .map(|entry| shows(entry).then_some(entry.key.timestamp.0))
          .collect(),
      )
    })
    .unwrap()
  }

  fn shown(page: &Page<i64>) -> Vec<i64> {
    page.items.iter().map(|listed| listed.item).collect()
  }

  #[test]
  fn a_read_stops_after_100_links_and_says_where_to_resume() {
    // Only the two oldest of 150 are shown, both beyond the first 100 examined.
    let oldest_two = |entry: &IndexEntry| entry.key.timestamp.0 <= 2;
    let first = read(150, PageInput::default(), oldest_two);
    assert!(first.items.is_empty(), "an empty page");
    assert_eq!(
      first.next.as_ref().map(|key| key.timestamp.0),
      Some(51),
      "that still has a next: the 100th link examined"
    );

    let second = read(
      150,
      PageInput {
        before: first.next,
        ..Default::default()
      },
      oldest_two,
    );
    assert_eq!(shown(&second), vec![2, 1]);
    assert_eq!(second.next, None);
  }

  #[test]
  fn next_is_the_last_link_examined_when_some_are_left_out() {
    let page = read(
      6,
      PageInput {
        limit: Some(2),
        ..Default::default()
      },
      |entry| entry.key.timestamp.0 % 2 == 0,
    );
    assert_eq!(shown(&page), vec![6, 4]);
    assert_eq!(page.next.map(|key| key.timestamp.0), Some(4));
  }

  #[test]
  fn the_pages_together_hold_each_shown_item_once_in_order() {
    // Up to four links share each timestamp, so a page often ends between two equal dates, and
    // every third item is left out.
    let entries = index_entries(
      (1..=250).map(|n| (Timestamp(i64::from(n / 4)), hash(n), hash(n))),
      |target| target,
    );
    let shown = |entry: &IndexEntry| entry.key.create_link_hash.get_raw_36()[1] % 3 != 0;
    let whole: Vec<PageKey> = entries
      .iter()
      .filter(|entry| shown(entry))
      .map(|entry| entry.key.clone())
      .collect();

    for limit in [1, 3, 7, 20, 100] {
      let mut walked = Vec::new();
      let mut before = None;
      let mut pages = 0;
      loop {
        pages += 1;
        assert!(
          pages <= entries.len(),
          "pages of {limit} never reach the end: the cursor does not move"
        );
        let input = PageInput {
          limit: Some(limit),
          before,
          since: None,
        };
        let page = read_page(entries.clone(), &input, |batch| {
          Ok(
            batch
              .iter()
              .map(|entry| shown(entry).then_some(()))
              .collect(),
          )
        })
        .unwrap();
        walked.extend(page.items.into_iter().map(|listed| listed.key));
        before = page.next;
        if before.is_none() {
          break;
        }
      }
      assert_eq!(
        walked, whole,
        "pages of {limit} skip, repeat or reorder an item"
      );
    }
  }

  #[test]
  fn a_limit_is_clamped_to_between_1_and_100_and_defaults_to_20() {
    let length = |limit| {
      read(
        150,
        PageInput {
          limit,
          ..Default::default()
        },
        |_| true,
      )
      .items
      .len()
    };
    assert_eq!(length(Some(0)), 1);
    assert_eq!(length(Some(500)), 100);
    assert_eq!(length(None), 20);
  }

  #[test]
  fn linking_an_item_again_does_not_move_it() {
    let entries = index_entries(
      [
        (Timestamp(1), hash(1), hash(10)),
        (Timestamp(2), hash(2), hash(20)),
        (Timestamp(3), hash(3), hash(11)),
      ],
      // Revision 11 is a revision of item 10.
      |target| if target == hash(11) { hash(10) } else { target },
    );
    let order: Vec<_> = entries
      .iter()
      .map(|entry| (entry.original_action_hash.clone(), entry.key.timestamp.0))
      .collect();
    assert_eq!(order, vec![(hash(20), 2), (hash(10), 1)]);
    assert_eq!(entries[1].linked, vec![hash(10), hash(11)]);
  }
}
