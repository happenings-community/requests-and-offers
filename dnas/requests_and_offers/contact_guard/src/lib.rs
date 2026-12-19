//! Whether a member is warranted, read before contact (#486).
//!
//! Holochain's guidance is to check an agent's warrants with `get_agent_activity` before
//! interacting with them. Holochain blocks a warranted agent by itself only on members
//! that hold the evidence; a member who does not (a light member, or about half of a
//! sharded network) never learns of the warrant unless it asks. Asking also spreads the
//! warrant, so Holochain then blocks almost everywhere.
//!
//! The answer has three values, not two. When no authority answers, Holochain does not
//! return an error: it returns a chain status of `Empty` with no warrants, which a yes or
//! no would read as "not warranted". Only `Warranted` refuses anything; `Unchecked` lets
//! the action through and the interface says so, because refusing on a slow network
//! would stop honest members. A fork alone does not count: an honest member forks their
//! own chain by restoring an old backup.
//!
//! This crate is used by coordinator zomes only. It is not part of `utils`, because
//! `utils` is compiled into the integrity zomes and any change to it, even code they
//! never call, changes every integrity zome's wasm and so the DNA hash (measured on the
//! 5820, 18 Dec 2026).

use hdk::prelude::*;

/// A contact refused because of a warrant.
#[derive(Debug, thiserror::Error)]
pub enum WarrantError {
  /// Holochain holds a warrant against one of the recipient's agents. The text describes
  /// the protection, not the person.
  #[error("The network's protections stop messages to this member")]
  RecipientWarranted,
  /// Every holder of a role is warranted, so a role message would reach nobody in it.
  #[error("The network's protections stop messages to every holder of this role")]
  RoleHoldersWarranted,
  /// Holochain holds a warrant against the other party of an exchange step that starts
  /// or deepens dealings (showing interest, proposing, countering, accepting). Steps
  /// that close dealings (declining, cancelling, completing, reviewing, withdrawing)
  /// stay open, so an honest member is never stuck with an exchange.
  #[error("The network's protections stop new exchange steps with this member")]
  CounterpartyWarranted,
  /// Holochain holds a warrant against a member being added to an organisation, as a
  /// member or a coordinator. Removing a member or leaving stays open.
  #[error("The network's protections stop adding this member to an organisation")]
  OrganisationMemberWarranted,
  /// Holochain holds a warrant against a member being accepted, or against the creator of
  /// an organisation being approved. Rejecting and suspending stay open.
  #[error("The network's protections stop accepting this member or an organisation they proposed")]
  AcceptanceWarranted,
}

impl From<WarrantError> for WasmError {
  fn from(err: WarrantError) -> Self {
    wasm_error!(WasmErrorInner::Guest(err.to_string()))
  }
}

/// What this device could learn about an agent, or about all of a member's agents.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarrantStatus {
  /// At least one warrant was found.
  Warranted,
  /// The chain is known and no warrant was found. Never proof: re-check before each act.
  NoneFound,
  /// Nobody answered, or the lookup failed.
  Unchecked,
}

/// The verdict from one answer: how many warrants it carried, and whether the authority
/// knew the chain at all.
pub fn verdict(warrants: usize, chain_known: bool) -> WarrantStatus {
  if warrants > 0 {
    WarrantStatus::Warranted
  } else if chain_known {
    WarrantStatus::NoneFound
  } else {
    WarrantStatus::Unchecked
  }
}

/// Two answers about the same agent (this device's own store, then the network): a
/// warrant in either wins, and one answer that knew the chain is enough to say none was
/// found.
pub fn either(a: WarrantStatus, b: WarrantStatus) -> WarrantStatus {
  use WarrantStatus::*;
  match (a, b) {
    (Warranted, _) | (_, Warranted) => Warranted,
    (NoneFound, _) | (_, NoneFound) => NoneFound,
    _ => Unchecked,
  }
}

/// A member with several agents: warranted if any agent is (the whole member, decision 1
/// of the scope), unchecked if any agent could not be checked, and none found only when
/// every agent was checked. A member with no known agent is unchecked.
pub fn all_of(statuses: impl IntoIterator<Item = WarrantStatus>) -> WarrantStatus {
  use WarrantStatus::*;
  let mut seen_any = false;
  let mut unchecked = false;
  for status in statuses {
    seen_any = true;
    match status {
      Warranted => return Warranted,
      Unchecked => unchecked = true,
      NoneFound => {}
    }
  }
  if !seen_any || unchecked {
    Unchecked
  } else {
    NoneFound
  }
}

/// The holders a role message goes to: every holder not found warranted. A holder with no
/// status (`None`) is the sender, who is never left out. `None` overall when holders were
/// given and all of them are warranted, so the send is refused rather than reaching
/// nobody in the role.
pub fn reachable_holders<T>(holders: Vec<(T, Option<WarrantStatus>)>) -> Option<Vec<T>> {
  let given = !holders.is_empty();
  let kept: Vec<T> = holders
    .into_iter()
    .filter(|(_, status)| *status != Some(WarrantStatus::Warranted))
    .map(|(holder, _)| holder)
    .collect();
  if given && kept.is_empty() {
    None
  } else {
    Some(kept)
  }
}

fn ask(agent: &AgentPubKey, options: GetOptions) -> WarrantStatus {
  match get_agent_activity(
    agent.clone(),
    ChainQueryFilter::new(),
    ActivityRequest::Status,
    options,
  ) {
    Ok(activity) => verdict(
      activity.warrants.len(),
      !matches!(activity.status, ChainStatus::Empty),
    ),
    Err(_) => WarrantStatus::Unchecked,
  }
}

/// One agent: this device's own store first, which is cheap and already holds any
/// warrant Holochain has acted on here; then the network, unless a warrant is already
/// known.
pub fn agent_warrant_status(agent: &AgentPubKey) -> WarrantStatus {
  let local = ask(agent, GetOptions::local());
  if local == WarrantStatus::Warranted {
    return local;
  }
  either(local, ask(agent, GetOptions::network()))
}

/// One agent, from this device's own store only. For checks that must stay cheap, such
/// as an incoming signal.
pub fn agent_warrant_status_local(agent: &AgentPubKey) -> WarrantStatus {
  ask(agent, GetOptions::local())
}

/// A member, from all of their agents.
pub fn member_warrant_status(agents: &[AgentPubKey]) -> WarrantStatus {
  all_of(agents.iter().map(agent_warrant_status))
}

#[cfg(test)]
mod tests {
  use super::WarrantStatus::*;
  use super::*;

  #[test]
  fn the_refusal_describes_the_protection_not_the_person() {
    assert_eq!(
      WarrantError::RecipientWarranted.to_string(),
      "The network's protections stop messages to this member"
    );
    assert_eq!(
      WarrantError::RoleHoldersWarranted.to_string(),
      "The network's protections stop messages to every holder of this role"
    );
    assert_eq!(
      WarrantError::CounterpartyWarranted.to_string(),
      "The network's protections stop new exchange steps with this member"
    );
    assert_eq!(
      WarrantError::OrganisationMemberWarranted.to_string(),
      "The network's protections stop adding this member to an organisation"
    );
    assert_eq!(
      WarrantError::AcceptanceWarranted.to_string(),
      "The network's protections stop accepting this member or an organisation they proposed"
    );
  }

  #[test]
  fn a_warranted_holder_is_left_out_and_the_rest_are_kept() {
    let holders = vec![
      ("a", Some(NoneFound)),
      ("m", Some(Warranted)),
      ("b", Some(Unchecked)),
    ];
    assert_eq!(reachable_holders(holders), Some(vec!["a", "b"]));
  }

  #[test]
  fn a_role_whose_holders_are_all_warranted_is_refused() {
    assert_eq!(
      reachable_holders(vec![("m", Some(Warranted)), ("n", Some(Warranted))]),
      None
    );
  }

  #[test]
  fn the_sender_is_never_left_out() {
    assert_eq!(
      reachable_holders(vec![("me", None), ("m", Some(Warranted))]),
      Some(vec!["me"])
    );
  }

  #[test]
  fn a_warrant_makes_an_agent_warranted_whatever_else_is_known() {
    assert_eq!(verdict(1, true), Warranted);
    assert_eq!(verdict(3, false), Warranted);
  }

  #[test]
  fn a_known_chain_without_warrants_is_none_found() {
    assert_eq!(verdict(0, true), NoneFound);
  }

  #[test]
  fn an_empty_answer_is_unchecked_not_none_found() {
    assert_eq!(verdict(0, false), Unchecked);
  }

  #[test]
  fn a_warrant_in_either_answer_wins() {
    for other in [Warranted, NoneFound, Unchecked] {
      assert_eq!(either(Warranted, other), Warranted);
      assert_eq!(either(other, Warranted), Warranted);
    }
  }

  #[test]
  fn one_answer_that_knew_the_chain_is_enough() {
    assert_eq!(either(NoneFound, Unchecked), NoneFound);
    assert_eq!(either(Unchecked, NoneFound), NoneFound);
    assert_eq!(either(Unchecked, Unchecked), Unchecked);
  }

  #[test]
  fn one_warranted_agent_makes_the_member_warranted() {
    assert_eq!(all_of([NoneFound, Warranted, Unchecked]), Warranted);
    assert_eq!(all_of([Unchecked, Warranted]), Warranted);
  }

  #[test]
  fn one_unchecked_agent_leaves_the_member_unchecked() {
    assert_eq!(all_of([NoneFound, Unchecked]), Unchecked);
  }

  #[test]
  fn a_member_is_none_found_only_when_every_agent_was_checked() {
    assert_eq!(all_of([NoneFound, NoneFound]), NoneFound);
    assert_eq!(all_of([NoneFound]), NoneFound);
  }

  #[test]
  fn a_member_with_no_known_agent_is_unchecked() {
    assert_eq!(all_of([]), Unchecked);
  }
}
