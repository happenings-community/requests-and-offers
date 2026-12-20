//! Validation of the chain of grants: a grant checks the one step above it,
//! a revocation checks the revoker's grant, and the index links that point at
//! grants carry the grant they index.
//!
//! The types and the shared checks are in `utils::grants`; this file is what
//! the administration zome, which registers the entries, enforces on them.

use hdi::prelude::*;
use std::str::FromStr;
use utils::errors::{invalid, GrantValidationError, InvitationValidationError};
use utils::grants::{
  device_belongs_to, grant_covers, grant_from_tag, load_grant, load_invitation, load_revocation,
  may_grant, role_available, root_is_valid, scope_fits, stewarding_present, Ability, Authority,
  Invitation, Offer, Role, RoleGrant, RoleRevocation, INVITATION_ENTRY_INDEX,
  ROLE_GRANT_ENTRY_INDEX,
};

/// A grant is valid when its role is known and held on this network (the
/// steward role needs the stewarding module), its scope fits the role, and what
/// authorised it holds: the progenitor's signature over the body, which may
/// grant `admin` only, or a valid grant above it whose holder wrote this one
/// and whose role may grant this role in this scope.
pub fn validate_role_grant(
  author: &AgentPubKey,
  grant: &RoleGrant,
  prev_action: Option<&ActionHash>,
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
      match root_is_valid(author, signature, &grant.body())? {
        // No progenitor key in the DNA properties: development, Sweettest. The
        // root is accepted, and the app's bootstrap guard is the only gate.
        None => Ok(ValidateCallbackResult::Valid),
        Some(Ok(())) => Ok(ValidateCallbackResult::Valid),
        Some(Err(reason)) => invalid(reason),
      }
    }
    Authority::Grant(above_hash) => {
      // Network roles are taken up by consent only (ruling 46): the first
      // administrator by the progenitor's root, every later administrator and
      // steward by accepting an invitation. A granter still writes member grants
      // (issued on acceptance) and the first coordinator's (on approval), where
      // the person's own act was the consent.
      if matches!(role, Role::Admin | Role::Steward) {
        return invalid(InvitationValidationError::NetworkRoleNeedsConsent);
      }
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
      Ok(ValidateCallbackResult::Valid)
    }
    Authority::Invitation { invitation, device } => {
      validate_accepted(author, grant, invitation, device, prev_action)
    }
  }
}

/// A grant accepted from an invitation (ruling 46): its holder wrote it; the
/// invitation is valid and offers exactly this role in this scope; the device
/// proof shows the holder's key is the invited person's; and this key has not
/// accepted the invitation before. The invitation was checked when written, so
/// its inviter could give the role then. Whether it was withdrawn, or the
/// inviter's grant revoked, since, is the read side's (ruling 12): validation
/// sees neither.
fn validate_accepted(
  author: &AgentPubKey,
  grant: &RoleGrant,
  invitation_hash: &ActionHash,
  device: &ActionHash,
  prev_action: Option<&ActionHash>,
) -> ExternResult<ValidateCallbackResult> {
  if &grant.holder != author {
    return invalid(InvitationValidationError::AcceptedNotByHolder);
  }
  let (invitation, _) = match load_invitation(invitation_hash)? {
    Ok(found) => found,
    Err(reason) => return invalid(reason),
  };
  let offered = Offer::Role {
    role: grant.role.clone(),
    scope: grant.scope.clone(),
  };
  if invitation.offer != offered {
    return invalid(InvitationValidationError::OffersSomethingElse);
  }
  if let Err(reason) = device_belongs_to(device, &invitation.invitee, author)? {
    return invalid(reason);
  }
  if accepted_before(author, invitation_hash, prev_action)? {
    return invalid(InvitationValidationError::UsedBefore);
  }
  Ok(ValidateCallbackResult::Valid)
}

/// Whether the author already wrote a grant accepted from this invitation,
/// earlier on their chain. Read from the action before this one back to
/// genesis: a position on the chain, as `live_interest_before` in the
/// exchanges zome, so no hash the grant carries can move the bound.
fn accepted_before(
  author: &AgentPubKey,
  invitation: &ActionHash,
  prev_action: Option<&ActionHash>,
) -> ExternResult<bool> {
  let Some(prev_action) = prev_action else {
    return Ok(false);
  };
  let activity = must_get_agent_activity(
    author.clone(),
    ChainFilter::new(prev_action.clone()).include_cached_entries(),
  )?;
  let zome = zome_info()?.id;
  for item in activity {
    let ActionData::Create(create) = &item.action.hashed.content.data else {
      continue;
    };
    let EntryType::App(def) = &create.entry_type else {
      continue;
    };
    if def.zome_index != zome || def.entry_index != EntryDefIndex(ROLE_GRANT_ENTRY_INDEX) {
      continue;
    }
    let entry = match item.cached_entry {
      Some(entry) => entry,
      None => must_get_entry(create.entry_hash.clone())?.content,
    };
    let Entry::App(bytes) = entry else {
      continue;
    };
    if let Ok(earlier) = RoleGrant::try_from(SerializedBytes::from(bytes)) {
      if matches!(&earlier.authority, Authority::Invitation { invitation: i, .. } if i == invitation) {
        return Ok(true);
      }
    }
  }
  Ok(false)
}

/// An invitation is valid when its author holds the grant it names and that
/// grant could give what it offers: a role this network has, in a scope that
/// fits it, that the grant may grant; or membership of an organisation, for a
/// grant that may add its members. Member grants are not offered: they come
/// with acceptance. The invited person is not checked here: an invitation to
/// a hash that is no one's User record can never be accepted, because no
/// device proof leads from it.
pub fn validate_invitation(
  author: &AgentPubKey,
  invitation: &Invitation,
) -> ExternResult<ValidateCallbackResult> {
  let (grant, _) = match load_grant(&invitation.grant)? {
    Ok(found) => found,
    Err(reason) => return invalid(reason),
  };
  if &grant.holder != author {
    return invalid(InvitationValidationError::NotByGrantHolder);
  }
  let inviter_role = match grant.parsed_role() {
    Ok(role) => role,
    Err(reason) => return invalid(reason),
  };
  match &invitation.offer {
    Offer::Role { role, scope } => {
      let role_offered = match Role::from_str(role) {
        Ok(role) => role,
        Err(reason) => return invalid(reason),
      };
      if role_offered == Role::Member {
        return invalid(InvitationValidationError::MemberRoleNotInvited);
      }
      if !role_available(role_offered, stewarding_present()?) {
        return invalid(GrantValidationError::NeedsStewarding(role.clone()));
      }
      if !scope_fits(role_offered, scope) {
        return invalid(if scope.is_some() {
          GrantValidationError::ScopeNotTaken(role.clone())
        } else {
          GrantValidationError::ScopeNeeded(role.clone())
        });
      }
      if !may_grant(inviter_role, &grant.scope, role_offered, scope) {
        return invalid(GrantValidationError::MayNotGrant {
          granter: grant.role.clone(),
          role: role.clone(),
        });
      }
      Ok(ValidateCallbackResult::Valid)
    }
    Offer::Membership { organization } => {
      let scope = Some(organization.clone());
      if grant_covers(inviter_role, &grant.scope, &Ability::AddMembers, &scope) {
        Ok(ValidateCallbackResult::Valid)
      } else {
        invalid(InvitationValidationError::MembershipNeedsAddMembers(
          GrantValidationError::DoesNotCover {
            role: grant.role.clone(),
            ability: "AddMembers".to_string(),
          }
          .to_string(),
        ))
      }
    }
  }
}

#[allow(dead_code)]
const _INVITATION_INDEX_IS_AFTER_REVOCATION: () = assert!(INVITATION_ENTRY_INDEX == 3);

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
  if !may_grant(authority_role, &authority.scope, revoked_role, &revoked.scope) {
    return invalid(GrantValidationError::MayNotRevoke {
      authority: authority.role.clone(),
      role: revoked.role.clone(),
    });
  }
  Ok(ValidateCallbackResult::Valid)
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
mod tests {
  use utils::grants::{ROLE_GRANT_ENTRY_INDEX, ROLE_REVOCATION_ENTRY_INDEX};

  use crate::UnitEntryTypes;

  /// `utils::grants::load_grant` finds a grant by its entry index in this zome,
  /// so the constants there must match the enum here.
  #[test]
  fn the_entry_indexes_other_zomes_rely_on_are_right() {
    assert_eq!(UnitEntryTypes::RoleGrant as u8, ROLE_GRANT_ENTRY_INDEX);
    assert_eq!(UnitEntryTypes::RoleRevocation as u8, ROLE_REVOCATION_ENTRY_INDEX);
  }
}

/// `InvitationsFor`: from the invited person's User record to an invitation,
/// written by its inviter. How a person finds the invitations made to them.
pub fn validate_invitations_for_link(
  link_author: &AgentPubKey,
  base: &AnyLinkableHash,
  target: &AnyLinkableHash,
) -> ExternResult<ValidateCallbackResult> {
  let Some(hash) = target.clone().into_action_hash() else {
    return invalid(InvitationValidationError::IndexLinkMismatch);
  };
  let (invitation, inviter) = match load_invitation(&hash)? {
    Ok(found) => found,
    Err(_) => return invalid(InvitationValidationError::IndexLinkMismatch),
  };
  if &inviter != link_author || base != &AnyLinkableHash::from(invitation.invitee) {
    return invalid(InvitationValidationError::IndexLinkMismatch);
  }
  Ok(ValidateCallbackResult::Valid)
}
