//! Validation of the chain of grants: a grant checks the one step above it,
//! a revocation checks the revoker's grant, and the index links that point at
//! grants carry the grant they index.
//!
//! The types and the shared checks are in `utils::grants`; this file is what
//! the administration zome, which registers the entries, enforces on them.

use hdi::prelude::*;
use utils::errors::{invalid, GrantValidationError};
use utils::grants::{
  admin_list_tag, admin_lists_anchor, founders_signed_list, AdminListTag, grant_from_tag, load_admin_list, load_admin_list_record,
  load_grant, load_revocation, majority,
  may_grant, quorum_met, role_available, root_is_valid, scope_fits, stewarding_present, AdminList,
  Authority, FoundingSeat, Role, RoleGrant, RoleRevocation, FOUNDING_SEAT_PURPOSE,
  MAX_LIST_MEMBERS,
};
use utils::DnaProperties;

/// A grant is valid when its role is known and held on this network (the
/// steward role needs the stewarding module), its scope fits the role, and what
/// authorised it holds: the progenitor's signature over the body, which may
/// grant `admin` only, or a valid grant above it whose holder wrote this one
/// and whose role may grant this role in this scope.
pub fn validate_role_grant(
  author: &AgentPubKey,
  prev_action: &Option<ActionHash>,
  seq: u32,
  at: Timestamp,
  grant: &RoleGrant,
) -> ExternResult<ValidateCallbackResult> {
  let role = match grant.parsed_role() {
    Ok(role) => role,
    Err(reason) => return invalid(reason),
  };
  if !role_available(role, stewarding_present()?) {
    return invalid(GrantValidationError::NeedsStewarding(grant.role.clone()));
  }
  if !scope_fits(role, &grant.scope) {
    return invalid(if grant.scope.is_some() {
      GrantValidationError::ScopeNotTaken(grant.role.clone())
    } else {
      GrantValidationError::ScopeNeeded(grant.role.clone())
    });
  }

  match &grant.authority {
    Authority::Progenitor { signature } => {
      if role != Role::Admin {
        return invalid(GrantValidationError::ProgenitorGrantsAdminsOnly);
      }
      // Spike for #616: where the network has founding keys, one key seats nobody.
      if DnaProperties::get_founding_quorum()?.is_some() {
        return invalid(GrantValidationError::FoundedByQuorum);
      }
      match root_is_valid(author, signature, &grant.body())? {
        // No progenitor key in the DNA properties: development, Sweettest. The
        // root is accepted, and the app's bootstrap guard is the only gate.
        None => Ok(ValidateCallbackResult::Valid),
        Some(Ok(())) => Ok(ValidateCallbackResult::Valid),
        Some(Err(reason)) => invalid(reason),
      }
    }
    Authority::Founders {
      signatures,
      not_after,
    } => {
      if role != Role::Admin {
        return invalid(GrantValidationError::FoundersGrantAdminsOnly);
      }
      let Some(founding) = DnaProperties::get_founding_quorum()? else {
        return invalid(GrantValidationError::NoFoundingKeys);
      };
      // Written by the agent it seats: a signed body carried by anyone else would be a
      // second grant nobody asked for.
      if &grant.holder != author {
        return invalid(GrantValidationError::FoundingGrantNotByHolder);
      }
      // A founding key signs seats and is never granted a role.
      if founding.keys.contains(author) {
        return invalid(GrantValidationError::FoundingKeySeated);
      }
      let seat = FoundingSeat {
        dna_hash: dna_info()?.hash,
        purpose: FOUNDING_SEAT_PURPOSE.to_string(),
        body: grant.body(),
        not_after: *not_after,
      };
      if let Err(reason) = quorum_met(
        &founding.keys,
        founding.quorum,
        signatures,
        |key, signature| verify_signature(key.clone(), signature.clone(), &seat),
      )? {
        return invalid(reason);
      }
      // The signatures expire, by the seat's own timestamp. Its author sets that, so the
      // expiry binds honest software only; a hand-built chain can backdate it. Against
      // replay, the seat's position does the work.
      if at > *not_after {
        return invalid(GrantValidationError::SeatExpired);
      }
      // The first thing the holder writes. Proved from the holder's own chain, read
      // from the action before the seat back to genesis (a fixed stretch, so every peer
      // reads the same): it is complete, it ends in the init-complete marker, and it
      // holds nothing but genesis, init's capability writes and that one marker. A seat
      // later on the chain, or after a second marker, is refused; one placed here after
      // other writes needs a second history of the holder's chain, a fork. A branch from
      // an earlier record is warranted and its author blocked; a second chain from
      // genesis is not warranted, but reads as forked to honest peers.
      match first_write(author, prev_action, seq)? {
        true => Ok(ValidateCallbackResult::Valid),
        false => invalid(GrantValidationError::SeatNotFirst),
      }
    }
    Authority::Grant(above_hash) => {
      let (above, _) = match load_grant(above_hash)? {
        Ok(found) => found,
        Err(reason) => return invalid(reason),
      };
      if &above.holder != author {
        return invalid(GrantValidationError::NotHolderOfParent);
      }
      let above_role = match above.parsed_role() {
        Ok(role) => role,
        Err(reason) => return invalid(reason),
      };
      if !may_grant(above_role, &above.scope, role, &grant.scope) {
        return invalid(GrantValidationError::MayNotGrant {
          granter: above.role.clone(),
          role: grant.role.clone(),
        });
      }
      // On a founded network, no grant names a founding key, by this route either.
      if let Some(founding) = DnaProperties::get_founding_quorum()? {
        if founding.keys.contains(&grant.holder) {
          return invalid(GrantValidationError::FoundingKeySeated);
        }
      }
      Ok(ValidateCallbackResult::Valid)
    }
  }
}

/// A revocation is valid when both grants it names are valid, the revoker
/// holds the authority named, and that authority may grant the revoked role:
/// you may withdraw what you could give.
pub fn validate_role_revocation(
  author: &AgentPubKey,
  revocation: &RoleRevocation,
) -> ExternResult<ValidateCallbackResult> {
  let (revoked, _) = match load_grant(&revocation.grant)? {
    Ok(found) => found,
    Err(reason) => return invalid(reason),
  };
  let (authority, _) = match load_grant(&revocation.authority)? {
    Ok(found) => found,
    Err(reason) => return invalid(reason),
  };
  if &authority.holder != author {
    return invalid(GrantValidationError::RevocationNotByHolder);
  }
  let (revoked_role, authority_role) = match (revoked.parsed_role(), authority.parsed_role()) {
    (Ok(r), Ok(a)) => (r, a),
    (Err(reason), _) | (_, Err(reason)) => return invalid(reason),
  };
  // On a founded network (spike for #616) no one administrator removes another: a seat
  // ends when a new admin list, signed by a majority of the last, leaves its holder off.
  if revoked_role == Role::Admin && DnaProperties::get_founding_quorum()?.is_some() {
    return invalid(GrantValidationError::AdminRemovedByList);
  }
  if !may_grant(authority_role, &authority.scope, revoked_role, &revoked.scope) {
    return invalid(GrantValidationError::MayNotRevoke {
      authority: authority.role.clone(),
      role: revoked.role.clone(),
    });
  }
  Ok(ValidateCallbackResult::Valid)
}

/// Spike for #616: an admin list. The first is signed by the founders' quorum; each later
/// one names the list it follows, has the next number, and is signed by a majority of that
/// list's members, or by the founders' quorum, who may settle a fork or replace a sole
/// administrator. Every member it drops carries a cut-off: a record of theirs, at the
/// position given. So a removed administrator cannot write a list alone, and a cut-off
/// cannot be invented. Signatures are checked before any cut-off is fetched.
pub fn validate_admin_list(list: &AdminList) -> ExternResult<ValidateCallbackResult> {
  if list.members.is_empty() {
    return invalid(GrantValidationError::ListEmpty);
  }
  if list.members.len() > MAX_LIST_MEMBERS {
    return invalid(GrantValidationError::ListTooLong);
  }
  for (i, member) in list.members.iter().enumerate() {
    if list.members[..i].contains(member) {
      return invalid(GrantValidationError::ListMemberTwice);
    }
  }
  // One order for the signatures, so the same signatures make the same entry.
  if list
    .signatures
    .windows(2)
    .any(|pair| pair[0].key >= pair[1].key)
  {
    return invalid(GrantValidationError::ListSignaturesOutOfOrder);
  }
  let Some(founding) = DnaProperties::get_founding_quorum()? else {
    return invalid(GrantValidationError::NoFoundingKeys);
  };
  if list
    .members
    .iter()
    .any(|member| founding.keys.contains(member))
  {
    return invalid(GrantValidationError::FoundingKeySeated);
  }
  let (previous, signers, needed): (Option<AdminList>, Vec<AgentPubKey>, u8) =
    match &list.previous {
      None => {
        if list.number != 0 {
          return invalid(GrantValidationError::ListNeedsPrevious);
        }
        if !list.removed.is_empty() {
          return invalid(GrantValidationError::CutOffNotRemoved);
        }
        (None, Vec::new(), 0)
      }
      Some(previous_hash) => {
        if list.number == 0 {
          return invalid(GrantValidationError::FirstListHasPrevious);
        }
        let Some((previous, _)) = load_admin_list(previous_hash)? else {
          return invalid(GrantValidationError::NotAnAdminList);
        };
        if previous.number.checked_add(1) != Some(list.number) {
          return invalid(GrantValidationError::ListNotNext);
        }
        let needed = majority(previous.members.len());
        let signers = previous.members.clone();
        (Some(previous), signers, needed)
      }
    };
  // Signed by a majority of the list before, or by the founders' quorum (only they sign a
  // first list). Every signature must verify and come from one of those keys, so nobody
  // can make another copy of a list by adding a signature that was never given.
  let may_sign = signers.len() + founding.keys.len();
  if list.signatures.len() > may_sign {
    return invalid(GrantValidationError::TooManySignatures {
      got: list.signatures.len(),
      keys: may_sign,
    });
  }
  let body = list.body(dna_info()?.hash);
  let (mut by_members, mut by_founders, mut stray) = (0usize, 0usize, false);
  for signature in &list.signatures {
    let member = signers.contains(&signature.key);
    let founder = founding.keys.contains(&signature.key);
    if !(member || founder)
      || !verify_signature(signature.key.clone(), signature.signature.clone(), &body)?
    {
      stray = true;
      continue;
    }
    if member {
      by_members += 1;
    }
    if founder {
      by_founders += 1;
    }
  }
  let by_founders_enough = by_founders >= founding.quorum as usize;
  let Some(previous) = previous else {
    if !by_founders_enough {
      return invalid(GrantValidationError::BelowQuorum {
        got: by_founders,
        needed: founding.quorum,
      });
    }
    if stray {
      return invalid(GrantValidationError::ListSignatureNotValid);
    }
    return Ok(ValidateCallbackResult::Valid);
  };
  if by_members < needed as usize && !by_founders_enough {
    return invalid(GrantValidationError::BelowQuorum {
      got: by_members,
      needed,
    });
  }
  if stray {
    return invalid(GrantValidationError::ListSignatureNotValid);
  }
  let dropped: Vec<&AgentPubKey> = previous
    .members
    .iter()
    .filter(|member| !list.members.contains(member))
    .collect();
  for cut in &list.removed {
    let named = list.removed.iter().filter(|c| c.agent == cut.agent).count();
    if !dropped.contains(&&cut.agent) || named != 1 {
      return invalid(GrantValidationError::CutOffNotRemoved);
    }
    let theirs = must_get_action(cut.action.clone())?;
    if theirs.action().author() != &cut.agent || theirs.action().action_seq() != cut.seq {
      return invalid(GrantValidationError::CutOffNotTheirs);
    }
  }
  if dropped
    .iter()
    .any(|agent| !list.removed.iter().any(|cut| &&cut.agent == agent))
  {
    return invalid(GrantValidationError::RemovalNeedsCutOff);
  }
  Ok(ValidateCallbackResult::Valid)
}

/// A link to an admin list is indexed under the list it follows: the fixed anchor for a
/// first list, otherwise the content hash of the list it names, so every copy of that
/// list, whatever its signatures, shares one index. Its author is the list's author, and its tag says truly whether the
/// founders' quorum signed the list, and what its entry and its content hash to.
pub fn validate_admin_list_link(
  link_author: &AgentPubKey,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
  tag: &LinkTag,
) -> ExternResult<ValidateCallbackResult> {
  let Some(target_hash) = target.clone().into_action_hash() else {
    return invalid(GrantValidationError::AdminListLink);
  };
  let Some((list, author, entry)) = load_admin_list_record(&target_hash)? else {
    return invalid(GrantValidationError::AdminListLink);
  };
  if &author != link_author {
    return invalid(GrantValidationError::AdminListLink);
  }
  let expected: AnyLinkableHash = match &list.previous {
    None => admin_lists_anchor().into(),
    Some(previous) => match load_admin_list(previous)? {
      Some((previous_list, _)) => previous_list.content()?.into(),
      None => return invalid(GrantValidationError::AdminListLink),
    },
  };
  if base != &expected {
    return invalid(GrantValidationError::AdminListLink);
  }
  let Some(founding) = DnaProperties::get_founding_quorum()? else {
    return invalid(GrantValidationError::NoFoundingKeys);
  };
  let by_founders = founders_signed_list(&list, &founding, dna_info()?.hash)?;
  let expected = AdminListTag {
    by_founders,
    entry,
    content: list.content()?,
  };
  if tag != &admin_list_tag(&expected) {
    return invalid(GrantValidationError::AdminListLink);
  }
  Ok(ValidateCallbackResult::Valid)
}

/// Whether an action at `seq`, after `prev_action`, is the first thing `author` writes:
/// the chain before it is complete back to genesis, ends in the init-complete marker,
/// and holds only genesis, capability grants or claims (which init may write) and that
/// one marker.
fn first_write(
  author: &AgentPubKey,
  prev_action: &Option<ActionHash>,
  seq: u32,
) -> ExternResult<bool> {
  let Some(prev) = prev_action else {
    return Ok(false);
  };
  // One fetch first: the action before the seat must be the marker. Only then is the
  // whole stretch read.
  if !matches!(
    must_get_action(prev.clone())?.action().data,
    ActionData::InitZomesComplete(_)
  ) {
    return Ok(false);
  }
  let chain = must_get_agent_activity(author.clone(), ChainFilter::new(prev.clone()))?;
  let steps: Vec<Step> = chain
    .iter()
    .map(|item| {
      let action = item.action.action();
      match &action.data {
        ActionData::Dna(_) | ActionData::AgentValidationPkg(_) => Step::Genesis,
        ActionData::InitZomesComplete(_) => Step::Marker {
          is_prev: item.action.as_hash() == prev,
        },
        ActionData::Create(_) => match action.entry_type() {
          Some(EntryType::AgentPubKey) | Some(EntryType::CapGrant) | Some(EntryType::CapClaim) => {
            Step::Genesis
          }
          _ => Step::Other,
        },
        _ => Step::Other,
      }
    })
    .collect();
  Ok(only_init_before(&steps, seq))
}

/// One action on the stretch before a founding seat, as [`only_init_before`] sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
  /// Genesis, or a capability write init may make.
  Genesis,
  /// The init-complete marker; `is_prev` when it is the action just before the seat.
  Marker { is_prev: bool },
  /// Anything else.
  Other,
}

/// Whether the stretch before a seat at `seq` is complete (one step per earlier
/// position) and holds only genesis and init's writes, with exactly one marker, the one
/// just before the seat.
fn only_init_before(steps: &[Step], seq: u32) -> bool {
  if steps.len() as u32 != seq {
    return false;
  }
  let mut markers = 0;
  for step in steps {
    match step {
      Step::Genesis => {}
      Step::Marker { is_prev: true } => markers += 1,
      Step::Marker { is_prev: false } | Step::Other => return false,
    }
  }
  markers == 1
}

/// The grant a link's tag carries, loaded and checked for a role. The link
/// must be written by the agent who wrote the grant: the index is the
/// granter's record of what they granted.
pub fn grant_in_tag(
  link_author: &AgentPubKey,
  tag: &LinkTag,
  role: Role,
) -> ExternResult<Result<RoleGrant, GrantValidationError>> {
  let hash = match grant_from_tag(tag) {
    Ok(hash) => hash,
    Err(reason) => return Ok(Err(reason)),
  };
  let (grant, granter) = match load_grant(&hash)? {
    Ok(found) => found,
    Err(reason) => return Ok(Err(reason)),
  };
  if &granter != link_author {
    return Ok(Err(GrantValidationError::IndexLinkNotByGranter));
  }
  if grant.parsed_role() != Ok(role) {
    return Ok(Err(GrantValidationError::IndexHoldsOtherRole {
      index: role.to_string(),
      carried: grant.role.clone(),
    }));
  }
  Ok(Ok(grant))
}

/// An index link from a holder's key to one of their grants (`AgentGrants`,
/// `holder_keyed`), or from a role's path to a grant (`AllGrants`): the tag
/// carries the grant, which is also the target, and a holder-keyed link starts
/// at the holder. The base is compared as a linkable hash: `holo_hash` turns
/// any entry hash into an agent key on request, so the path hash of an
/// `AllGrants` link would read as a key and never match.
pub fn validate_grant_index_link(
  link_author: &AgentPubKey,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
  tag: &LinkTag,
  holder_keyed: bool,
) -> ExternResult<ValidateCallbackResult> {
  let hash = match grant_from_tag(tag) {
    Ok(hash) => hash,
    Err(reason) => return invalid(reason),
  };
  if target != &AnyLinkableHash::from(hash.clone()) {
    return invalid(GrantValidationError::IndexLinkTargetMismatch);
  }
  let (grant, granter) = match load_grant(&hash)? {
    Ok(found) => found,
    Err(reason) => return invalid(reason),
  };
  if &granter != link_author {
    return invalid(GrantValidationError::IndexLinkNotByGranter);
  }
  if holder_keyed && base != &AnyLinkableHash::from(grant.holder) {
    return invalid(GrantValidationError::AgentIndexHoldsOthers);
  }
  Ok(ValidateCallbackResult::Valid)
}

/// A holder-keyed role index link (`AgentAdministrators`; the stewarding
/// module's roster links take the same shape):
/// the base is the holder of the grant in the tag.
pub fn validate_holder_role_link(
  link_author: &AgentPubKey,
  base: &AnyLinkableHash,
  tag: &LinkTag,
  role: Role,
) -> ExternResult<ValidateCallbackResult> {
  let grant = match grant_in_tag(link_author, tag, role)? {
    Ok(grant) => grant,
    Err(reason) => return invalid(reason),
  };
  if base != &AnyLinkableHash::from(grant.holder) {
    return invalid(GrantValidationError::HolderLinkBaseMismatch(role.to_string()));
  }
  Ok(ValidateCallbackResult::Valid)
}

/// A roster link (`AllAdministrators`): the target is
/// a user entity, which the grant does not name, so the link is checked for
/// its grant and its author only.
pub fn validate_roster_link(
  link_author: &AgentPubKey,
  tag: &LinkTag,
  role: Role,
) -> ExternResult<ValidateCallbackResult> {
  match grant_in_tag(link_author, tag, role)? {
    Ok(_) => Ok(ValidateCallbackResult::Valid),
    Err(reason) => invalid(reason),
  }
}

/// A `GrantRevocations` link: from a grant to a valid revocation of it,
/// written by the revoker.
pub fn validate_grant_revocation_link(
  link_author: &AgentPubKey,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
) -> ExternResult<ValidateCallbackResult> {
  let Some(target_hash) = target.clone().into_action_hash() else {
    return invalid(GrantValidationError::RevocationLinkTarget);
  };
  // By entry type, not by shape: see `load_revocation`.
  let Some((revocation, revoker)) = load_revocation(&target_hash)? else {
    return invalid(GrantValidationError::RevocationLinkTarget);
  };
  if &revoker != link_author {
    return invalid(GrantValidationError::RevocationLinkNotByRevoker);
  }
  if base != &AnyLinkableHash::from(revocation.grant) {
    return invalid(GrantValidationError::RevocationLinkBase);
  }
  Ok(ValidateCallbackResult::Valid)
}

#[cfg(test)]
mod first_write_tests {
  use super::{only_init_before, Step};

  const G: Step = Step::Genesis;
  const M: Step = Step::Marker { is_prev: true };

  /// Genesis (three actions), init's capability grant, the marker: the seat at
  /// position 5 is the first write. Taking out the marker check, the stray-write
  /// check or the length check each turns one of the refusals here into a pass.
  #[test]
  fn only_genesis_and_init_come_before_a_founding_seat() {
    assert!(only_init_before(&[G, G, G, G, M], 5));
    assert!(only_init_before(&[G, G, G, M], 4));
    // A gap: the stretch is not the whole chain.
    assert!(!only_init_before(&[G, G, M], 4));
    // A write of the holder's own before the seat.
    assert!(!only_init_before(&[G, G, G, Step::Other, M], 5));
    // A second marker, earlier on the chain.
    assert!(!only_init_before(
      &[G, G, G, Step::Marker { is_prev: false }, M],
      5
    ));
    // A marker that is not the action just before the seat.
    assert!(!only_init_before(
      &[G, G, G, Step::Marker { is_prev: false }, G],
      5
    ));
    // No marker at all.
    assert!(!only_init_before(&[G, G, G, G], 4));
    assert!(!only_init_before(&[], 0));
  }
}

#[cfg(test)]
mod tests {
  use utils::grants::{ROLE_GRANT_ENTRY_INDEX, ROLE_REVOCATION_ENTRY_INDEX};

  use crate::UnitEntryTypes;

  /// `utils::grants::load_grant` finds a grant by its entry index in this zome,
  /// so the constants there must match the enum here.
  #[test]
  fn the_entry_indexes_other_zomes_rely_on_are_right() {
    assert_eq!(UnitEntryTypes::RoleGrant as u8, ROLE_GRANT_ENTRY_INDEX);
    assert_eq!(
      UnitEntryTypes::RoleRevocation as u8,
      ROLE_REVOCATION_ENTRY_INDEX
    );
    assert_eq!(
      UnitEntryTypes::AdminList as u8,
      utils::grants::ADMIN_LIST_ENTRY_INDEX
    );
  }
}
