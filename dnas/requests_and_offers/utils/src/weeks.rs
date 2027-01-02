//! Weekly buckets for the active listing lists (#626, the pagination note).
//!
//! An active request or offer is linked from the bucket of the week its create
//! action was written in, `requests.active.w{n}`, never from one anchor. Each
//! bucket that exists is listed on an index, `requests.active.weeks`, by a link
//! whose tag carries `n`, since a path hash cannot be turned back into a week.
//! Validation checks both against the timestamps it has; readers walk the index.
//! The same for offers.

use hdk::prelude::*;

use crate::errors::LinkProblem;

/// One week, in microseconds. Weeks are counted from the Unix epoch, so each
/// starts on a Thursday at 00:00 UTC.
pub const WEEK_MICROS: i64 = 604_800_000_000;

/// The first week readers walk: the week of 1 January 2027. The buckets come with
/// the network reset of #687 to #691 (#234), which Beta 1 ships. A week before it can only be a false one, dated back
/// by a modified client, and walking every empty bucket back to 1970 would slow
/// each first page. A listing whose author's clock was set before this week is
/// not listed.
pub const FIRST_WEEK: i64 = 2974;

/// How far ahead of the reader's own clock a week or a listing may start and still
/// be read: an allowance for honest clocks that run a little fast. Validation has
/// no clock, so a modified client can date a link ahead; readers leave it out
/// until its time comes.
pub const AHEAD_MICROS: i64 = 3_600_000_000;

/// The week a timestamp falls in.
pub fn week_of(timestamp: Timestamp) -> i64 {
  timestamp.as_micros().div_euclid(WEEK_MICROS)
}

/// The name of a list's bucket for a week, such as `requests.active.w2974`.
pub fn bucket_name(list: &str, week: i64) -> String {
  format!("{}.w{}", list, week)
}

/// The name of a list's index of weeks, such as `requests.active.weeks`.
pub fn weeks_name(list: &str) -> String {
  format!("{}.weeks", list)
}

/// The path hash of a list's bucket for a week.
pub fn bucket_hash(list: &str, week: i64) -> ExternResult<EntryHash> {
  Path::from(bucket_name(list, week)).path_entry_hash()
}

/// The path hash of a list's index of weeks.
pub fn weeks_hash(list: &str) -> ExternResult<EntryHash> {
  Path::from(weeks_name(list)).path_entry_hash()
}

/// The tag of a week link: the week, as eight little-endian bytes.
pub fn week_tag(week: i64) -> LinkTag {
  LinkTag::new(week.to_le_bytes().to_vec())
}

/// The week a week link's tag names, or `None` if the tag is not one.
pub fn week_from_tag(tag: &LinkTag) -> Option<i64> {
  let bytes: [u8; 8] = tag.0.as_slice().try_into().ok()?;
  Some(i64::from_le_bytes(bytes))
}

/// Whether a link is dated further ahead of the reader's clock than the allowance.
pub fn dated_ahead(link_timestamp: Timestamp, now: Timestamp) -> bool {
  link_timestamp.as_micros() > now.as_micros().saturating_add(AHEAD_MICROS)
}

/// The weeks a reader walks, newest first, once each: those from [`FIRST_WEEK`]
/// that start no further ahead of its clock than [`AHEAD_MICROS`].
pub fn weeks_to_read(weeks: impl IntoIterator<Item = i64>, now: Timestamp) -> Vec<i64> {
  let latest_start = now.as_micros().saturating_add(AHEAD_MICROS);
  let mut kept: Vec<i64> = weeks
    .into_iter()
    .filter(|week| *week >= FIRST_WEEK && week.saturating_mul(WEEK_MICROS) <= latest_start)
    .collect();
  kept.sort_unstable_by(|a, b| b.cmp(a));
  kept.dedup();
  kept
}

/// What a reader keeps of the links it gathered from the buckets, in the order the
/// active lists have always had, oldest first: every link but one dated further
/// ahead of its clock than the allowance, which validation cannot refuse.
pub fn in_read_order(mut links: Vec<Link>, now: Timestamp) -> Vec<Link> {
  links.retain(|link| !dated_ahead(link.timestamp, now));
  links.sort_by(|a, b| a.timestamp.cmp(&b.timestamp).then_with(|| a.create_link_hash.cmp(&b.create_link_hash)));
  links
}

/// Validation for an active-list link: its base is the bucket of the week its
/// target, a listing's original create, was written in.
pub fn check_in_its_week(
  list: &str,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
) -> ExternResult<Result<(), LinkProblem>> {
  let Some(target) = target.clone().into_action_hash() else {
    return Ok(Err(LinkProblem::NotARecord("target".to_string())));
  };
  let week = week_of(must_get_action(target)?.action().timestamp());
  if base.clone().into_entry_hash() == Some(bucket_hash(list, week)?) {
    Ok(Ok(()))
  } else {
    Ok(Err(LinkProblem::NotItsWeek(week)))
  }
}

/// Validation for a week link: its base is the list's index of weeks, its tag names
/// a week, the week is the one the link is written in or the one before (a listing
/// created at the turn of a week links a moment later), and its target is that
/// week's bucket.
pub fn check_week_link(
  list: &str,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
  tag: &LinkTag,
  written_at: Timestamp,
) -> ExternResult<Result<(), LinkProblem>> {
  if base.clone().into_entry_hash() != Some(weeks_hash(list)?) {
    return Ok(Err(LinkProblem::NotOneOfPaths { which: "base".to_string(), paths: weeks_name(list) }));
  }
  let Some(week) = week_from_tag(tag) else {
    return Ok(Err(LinkProblem::WeekTagNotAWeek));
  };
  let now = week_of(written_at);
  if week != now && week != now - 1 {
    return Ok(Err(LinkProblem::WeekNotOfItsTime(week)));
  }
  if target.clone().into_entry_hash() != Some(bucket_hash(list, week)?) {
    return Ok(Err(LinkProblem::WeekTargetNotItsBucket(week)));
  }
  Ok(Ok(()))
}

#[cfg(test)]
mod tests {
  use super::*;

  fn at_week(week: i64, offset_micros: i64) -> Timestamp {
    Timestamp::from_micros(week * WEEK_MICROS + offset_micros)
  }

  #[test]
  fn a_week_starts_at_its_first_microsecond() {
    assert_eq!(week_of(at_week(FIRST_WEEK, 0)), FIRST_WEEK);
    assert_eq!(week_of(at_week(FIRST_WEEK, -1)), FIRST_WEEK - 1);
    assert_eq!(week_of(at_week(FIRST_WEEK, WEEK_MICROS - 1)), FIRST_WEEK);
  }

  #[test]
  fn the_first_week_is_the_week_of_the_first_of_january_2027() {
    // 2027-01-01T00:00:00Z, and 2026-12-31T00:00:00Z when that week starts.
    assert_eq!(week_of(Timestamp::from_micros(1_798_761_600_000_000)), FIRST_WEEK);
    assert_eq!(FIRST_WEEK * WEEK_MICROS, 1_798_675_200_000_000);
  }

  #[test]
  fn a_week_tag_reads_back_and_nothing_else_does() {
    assert_eq!(week_from_tag(&week_tag(2974)), Some(2974));
    assert_eq!(week_from_tag(&LinkTag::new(vec![])), None);
    assert_eq!(week_from_tag(&LinkTag::new(vec![1, 2, 3])), None);
  }

  #[test]
  fn names_are_the_list_then_the_week() {
    assert_eq!(bucket_name("requests.active", 2974), "requests.active.w2974");
    assert_eq!(weeks_name("offers.active"), "offers.active.weeks");
  }

  /// **To make it go red:** drop either filter in `weeks_to_read`, or its dedup.
  #[test]
  fn readers_walk_real_weeks_newest_first_once_each() {
    let now = at_week(FIRST_WEEK + 3, 10);
    let weeks = [FIRST_WEEK + 1, FIRST_WEEK + 3, FIRST_WEEK - 1, 0, FIRST_WEEK + 1, FIRST_WEEK + 4, FIRST_WEEK];
    assert_eq!(weeks_to_read(weeks, now), vec![FIRST_WEEK + 3, FIRST_WEEK + 1, FIRST_WEEK]);
  }

  #[test]
  fn a_week_starting_within_the_allowance_is_read() {
    let next = FIRST_WEEK + 4;
    let just_before = at_week(next, -AHEAD_MICROS);
    assert_eq!(weeks_to_read([next], just_before), vec![next]);
    assert!(weeks_to_read([next], at_week(next, -AHEAD_MICROS - 1)).is_empty());
  }

  fn link_at(micros: i64, id: u8) -> Link {
    Link {
      author: AgentPubKey::from_raw_36(vec![0; 36]),
      base: EntryHash::from_raw_36(vec![1; 36]).into(),
      target: ActionHash::from_raw_36(vec![id; 36]).into(),
      timestamp: Timestamp::from_micros(micros),
      zome_index: 0.into(),
      link_type: 0.into(),
      tag: LinkTag::new(vec![]),
      create_link_hash: ActionHash::from_raw_36(vec![id; 36]),
    }
  }

  /// **To make it go red:** drop the `retain` in `in_read_order` (the link dated ahead
  /// is kept), or its sort (the links come back in the order gathered).
  #[test]
  fn readers_keep_links_oldest_first_and_leave_out_one_dated_ahead() {
    let now = at_week(FIRST_WEEK + 2, 0);
    let gathered = vec![
      link_at(now.as_micros() - 10, 3),
      link_at(now.as_micros() + AHEAD_MICROS + 1, 9),
      link_at(now.as_micros() - WEEK_MICROS, 1),
      link_at(now.as_micros() + AHEAD_MICROS, 5),
    ];
    let kept: Vec<u8> = in_read_order(gathered, now)
      .into_iter()
      .map(|link| link.create_link_hash.get_raw_36()[0])
      .collect();
    assert_eq!(kept, vec![1, 3, 5]);
  }

  /// **To make it go red:** drop the allowance from `dated_ahead`.
  #[test]
  fn a_link_dated_beyond_the_allowance_is_ahead() {
    let now = at_week(FIRST_WEEK + 1, 0);
    assert!(!dated_ahead(Timestamp::from_micros(now.as_micros() + AHEAD_MICROS), now));
    assert!(dated_ahead(Timestamp::from_micros(now.as_micros() + AHEAD_MICROS + 1), now));
    assert!(!dated_ahead(Timestamp::from_micros(now.as_micros() - WEEK_MICROS), now));
  }
}
