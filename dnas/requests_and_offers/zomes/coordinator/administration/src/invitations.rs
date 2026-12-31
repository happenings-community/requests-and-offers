//! Invitations (stewarding step 2, ruling 46): offered by someone who could
//! give the role or membership, taken up by the person themselves.
//!
//! `invite` writes the offer and links it from the invited person's User
//! record; `get_my_invitations` lists the live ones made to the caller;
//! `accept_invitation` writes the caller's own grant (or membership link) from
//! one; `withdraw_invitation` deletes it. Validation checks who may invite and
//! that an acceptance is the invited person's, once per device. Whether an
//! invitation was withdrawn, or its inviter's grant revoked, before it was
//! accepted is checked here, on the read side ([`accepted_in_time`]).

use administration_integrity::*;
use hdk::prelude::*;
use utils::{
  errors::{AdministrationError, CommonError},
  external_local_call,
  grants::{grant_tag, Ability, Authority, Invitation, Offer, Role, RoleGrant},
};

use crate::grants::{can_local, write_grant};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct InviteInput {
  /// The invited person's User record, original hash.
  pub invitee: ActionHash,
  pub offer: Offer,
}

/// An invitation made to the caller that they can still accept.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct InvitationView {
  pub hash: ActionHash,
  pub invitation: Invitation,
  pub inviter: AgentPubKey,
  pub at: Timestamp,
  /// The name of the organisation the invitation is into (membership, or a role scoped
  /// to it), so two invitations from different organisations read differently.
  #[serde(default)]
  pub organization_name: Option<String>,
}

/// Only the name of an organisation, read from its latest revision.
#[derive(Deserialize, Debug)]
struct NamedOrganization {
  name: String,
}

/// The organisation an offer is into, if any.
fn offer_organization(offer: &Offer) -> Option<ActionHash> {
  match offer {
    Offer::Membership { organization } => Some(organization.clone()),
    Offer::Role { scope, .. } => scope.clone(),
  }
}

fn organization_name(organization: &ActionHash) -> ExternResult<Option<String>> {
  let record: Option<Record> =
    external_local_call("get_latest_organization_record", "users_organizations", organization.clone())?;
  Ok(
    record
      .and_then(|record| match record.entry().as_option() {
        Some(Entry::App(bytes)) => decode::<_, NamedOrganization>(bytes.bytes()).ok(),
        _ => None,
      })
      .map(|organization| organization.name),
  )
}

/// Whether this device has already taken up an invitation: a grant it wrote from it,
/// revoked since or not, or a member link it wrote carrying it, removed since or not.
/// An invitation is spent once taken up (Sam, 29 December, on #697): someone removed
/// from an organisation, or from a role, returns only by a new invitation.
fn taken_up(invitation: &ActionHash) -> ExternResult<bool> {
  let prefix = invitation.get_raw_39();
  for record in query(ChainQueryFilter::new().include_entries(true))? {
    match &record.action().data {
      ActionData::CreateLink(link) if link.tag.0.starts_with(prefix) => return Ok(true),
      ActionData::Create(_) => {
        if let Ok(Some(grant)) = record.entry().to_app_option::<RoleGrant>() {
          if matches!(&grant.authority, Authority::Invitation { invitation: taken, .. } if taken == invitation) {
            return Ok(true);
          }
        }
      }
      _ => {}
    }
  }
  Ok(false)
}

/// The caller's User record and the `UserAgents` link that proves this device
/// is theirs.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MyDevice {
  pub user: ActionHash,
  pub device: ActionHash,
}

/// Input to `users_organizations`'s `accept_membership` and
/// `link_accepted_coordinator`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AcceptedInput {
  pub invitation: ActionHash,
  pub organization: ActionHash,
  pub device: ActionHash,
  /// The coordinator grant just written, for `link_accepted_coordinator`.
  pub grant: Option<ActionHash>,
}

fn my_device() -> ExternResult<MyDevice> {
  external_local_call("get_my_device", "users_organizations", ())
}

/// The caller's grant that may give what an offer offers.
fn inviting_grant(offer: &Offer) -> ExternResult<ActionHash> {
  let me = agent_info()?.agent_initial_pubkey;
  let found = match offer {
    Offer::Role { role, scope } => {
      let role: Role = role.parse().map_err(|_| AdministrationError::UnknownRole(role.clone()))?;
      can_local(&me, &Ability::Grant(role), scope)?
    }
    Offer::Membership { organization } => {
      can_local(&me, &Ability::AddMembers, &Some(organization.clone()))?
    }
  };
  found.ok_or_else(|| AdministrationError::Unauthorized.into())
}

/// What one agent tells another directly, outside the DHT. Carries a hash and never
/// content: the recipient reads its own invitations, under their own rules.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "type")]
pub enum RemotePayload {
  /// An invitation for you may be waiting at this hash.
  InvitationWaiting { hash: ActionHash },
  /// Your membership status may have changed: the new status is at this hash.
  StatusChanged { hash: ActionHash },
}

/// What `recv_remote_signal` shows this agent's own interface.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "type")]
pub enum RemoteSignal {
  InvitationWaiting { hash: ActionHash, from: AgentPubKey },
  StatusChanged { hash: ActionHash, from: AgentPubKey },
}

/// Signals a member's devices that their status changed, after an administrator or
/// steward decided it. Best effort and never an error: the status on the DHT is the
/// decision, and the member's app also reads it on start, on focus and on a slow poll.
pub fn signal_status_changed(user: &ActionHash, status: &ActionHash) {
  if let Ok(agents) = crate::external_calls::get_user_agents(user.clone()) {
    if !agents.is_empty() {
      let _ = send_remote_signal(RemotePayload::StatusChanged { hash: status.clone() }, agents);
    }
  }
}

/// Offers a role or a membership to a person, on the caller's grant, and tells
/// their devices it is waiting. The invitation on the DHT is the delivery: the
/// signal only saves them from waiting until they next open or return to the app.
#[hdk_extern]
pub fn invite(input: InviteInput) -> ExternResult<ActionHash> {
  let grant = inviting_grant(&input.offer)?;
  // A grant accepted from this invitation lies one step further from the root than
  // the inviting grant; past the limit it would count for nothing, so refuse now.
  if steps_to_root(&grant)? + 1 > MAX_CONSENT_DEPTH {
    return Err(AdministrationError::InvitationTooDeep.into());
  }
  let invitation = Invitation {
    invitee: input.invitee.clone(),
    offer: input.offer,
    grant,
  };
  let hash = create_entry(&EntryTypes::Invitation(invitation))?;
  create_link(input.invitee.clone(), hash.clone(), LinkTypes::InvitationsFor, ())?;
  // Best effort, as messaging's nudges: a device that is offline, or not yet in this
  // agent's peer store, is skipped without an error, and finds the invitation itself.
  if let Ok(agents) = crate::external_calls::get_user_agents(input.invitee) {
    if !agents.is_empty() {
      let _ = send_remote_signal(RemotePayload::InvitationWaiting { hash: hash.clone() }, agents);
    }
  }
  Ok(hash)
}

/// Called remotely by an inviter, or by whoever decided this agent's status, permitted
/// by the cap grant in `init`. The hash is a claim, not a fact: the interface only takes
/// it as a cue to read this agent's own invitations or status again, which is where it
/// decides what is really so.
#[hdk_extern]
pub fn recv_remote_signal(payload: RemotePayload) -> ExternResult<()> {
  let from = call_info()?.provenance;
  match payload {
    RemotePayload::InvitationWaiting { hash } => {
      emit_signal(RemoteSignal::InvitationWaiting { hash, from })
    }
    RemotePayload::StatusChanged { hash } => emit_signal(RemoteSignal::StatusChanged { hash, from }),
  }
}

/// Withdraws an invitation the caller made. A grant already accepted from it
/// stands; one accepted after this is not counted ([`accepted_in_time`]).
#[hdk_extern]
pub fn withdraw_invitation(invitation: ActionHash) -> ExternResult<ActionHash> {
  delete_entry(invitation)
}

/// Whether the invitation was still open at `at` (not withdrawn, and its inviter's
/// grant not revoked, before then), with the moment it was written. `None` when the
/// invitation can't be read, which counts as not open.
fn open_at_with_time(invitation_hash: &ActionHash, at: Timestamp) -> ExternResult<Option<(Invitation, Timestamp)>> {
  let Some(details) = get_details(invitation_hash.clone(), GetOptions::default())? else {
    return Ok(None);
  };
  let Details::Record(details) = details else {
    return Ok(None);
  };
  if details.deletes.iter().any(|delete| delete.action().timestamp() <= at) {
    return Ok(None);
  }
  let Ok(Some(invitation)) = details.record.entry().to_app_option::<Invitation>() else {
    return Ok(None);
  };
  let revocations = get_links(
    LinkQuery::new(
      invitation.grant.clone(),
      LinkTypes::GrantRevocations
        .try_into_filter()
        .map_err(|e| CommonError::LinkError(e.to_string()))?,
    ),
    GetStrategy::Network,
  )?;
  if revocations.iter().any(|link| link.timestamp <= at) {
    return Ok(None);
  }
  Ok(Some((invitation, details.record.action().timestamp())))
}

/// Input to `users_organizations`'s `membership_ended_between`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MembershipEndedInput {
  pub organization: ActionHash,
  pub member: ActionHash,
  pub since: Timestamp,
  pub until: Timestamp,
}

/// Whether what an invitation offers was taken from its invitee after the invitation
/// was written (`since`) and at or before `until`: a grant of that role and scope,
/// held by any of their devices, revoked; or their membership of that organisation
/// removed, or left. An invitation written before someone was removed is spent with
/// the removal, as one they took up is: they return only by a new invitation.
///
/// A coordinator invitation is into an organisation too, so a removal from that
/// organisation's membership also spends it: someone who took up a membership
/// invitation while a coordinator one was open, and was then removed as a member,
/// held no coordinator grant to revoke.
fn ended_since_invited(invitation: &Invitation, since: Timestamp, until: Timestamp) -> ExternResult<bool> {
  match &invitation.offer {
    Offer::Role { role, scope } => {
      if let (Ok(Role::OrgCoordinator), Some(organization)) = (role.parse::<Role>(), scope) {
        let removed: bool = external_local_call(
          "membership_ended_between",
          "users_organizations",
          MembershipEndedInput {
            organization: organization.clone(),
            member: invitation.invitee.clone(),
            since,
            until,
          },
        )?;
        if removed {
          return Ok(true);
        }
      }
      for agent in crate::external_calls::get_user_agents(invitation.invitee.clone())? {
        let grants = get_links(
          LinkQuery::new(
            agent,
            LinkTypes::AgentGrants
              .try_into_filter()
              .map_err(|e| CommonError::LinkError(e.to_string()))?,
          ),
          GetStrategy::Network,
        )?;
        for link in grants {
          let Some(hash) = link.target.into_action_hash() else {
            continue;
          };
          let Some(record) = get(hash.clone(), GetOptions::default())? else {
            continue;
          };
          let Ok(Some(grant)) = record.entry().to_app_option::<RoleGrant>() else {
            continue;
          };
          if &grant.role != role || &grant.scope != scope {
            continue;
          }
          let revocations = get_links(
            LinkQuery::new(
              hash,
              LinkTypes::GrantRevocations
                .try_into_filter()
                .map_err(|e| CommonError::LinkError(e.to_string()))?,
            ),
            GetStrategy::Network,
          )?;
          if revocations.iter().any(|r| r.timestamp > since && r.timestamp <= until) {
            return Ok(true);
          }
        }
      }
      Ok(false)
    }
    Offer::Membership { organization } => external_local_call(
      "membership_ended_between",
      "users_organizations",
      MembershipEndedInput {
        organization: organization.clone(),
        member: invitation.invitee.clone(),
        since,
        until,
      },
    ),
  }
}

/// How many invitations and grants lie between a grant and the network's root: what
/// [`inviter_grant_counted`] walks. A grant from an invitation on this one lies one
/// further.
fn steps_to_root(grant_hash: &ActionHash) -> ExternResult<usize> {
  let mut steps = 0;
  let mut current = grant_hash.clone();
  while steps <= MAX_CONSENT_DEPTH {
    let Some(record) = get(current.clone(), GetOptions::default())? else {
      break;
    };
    let Ok(Some(grant)) = record.entry().to_app_option::<RoleGrant>() else {
      break;
    };
    current = match grant.authority {
      Authority::Progenitor { .. } => break,
      Authority::Grant(parent) => parent,
      Authority::Invitation { invitation, .. } => {
        match get(invitation, GetOptions::default())?.and_then(|r| r.entry().to_app_option::<Invitation>().ok().flatten()) {
          Some(invitation) => invitation.grant,
          None => break,
        }
      }
    };
    steps += 1;
  }
  Ok(steps)
}

/// How many invitations deep consent is followed before a grant stops counting.
/// Each step is an invitation written on a grant that itself came from one; real
/// chains are a step or two (the progenitor's root, an administrator, an invitation).
const MAX_CONSENT_DEPTH: usize = 8;

/// Whether the grant an invitation rests on counted when the invitation was
/// written: not revoked by then, and itself consented to, all the way up.
///
/// Without this, a grant the readers refuse (one accepted from a withdrawn
/// invitation, or a forced coordinator seat) is still valid, so its holder could
/// write a fresh invitation on it, to themselves, and accept that: the fresh
/// invitation is open and its grant unrevoked, and the laundered grant counts.
fn inviter_grant_counted(grant_hash: &ActionHash, at: Timestamp, depth: usize) -> ExternResult<bool> {
  grant_counted_as(grant_hash, at, depth, false)
}

/// As [`inviter_grant_counted`]; with `while_organisation_out`, the grant's own
/// organisation is not asked (its holder still is). Grants further up the chain are
/// always asked in full.
fn grant_counted_as(grant_hash: &ActionHash, at: Timestamp, depth: usize, while_organisation_out: bool) -> ExternResult<bool> {
  if depth > MAX_CONSENT_DEPTH {
    return Ok(false);
  }
  let Some(record) = get(grant_hash.clone(), GetOptions::default())? else {
    return Ok(false);
  };
  let Ok(Some(grant)) = record.entry().to_app_option::<RoleGrant>() else {
    return Ok(false);
  };
  let revocations = get_links(
    LinkQuery::new(
      grant_hash.clone(),
      LinkTypes::GrantRevocations
        .try_into_filter()
        .map_err(|e| CommonError::LinkError(e.to_string()))?,
    ),
    GetStrategy::Network,
  )?;
  if revocations.iter().any(|link| link.timestamp <= at) {
    return Ok(false);
  }
  // Its holder, and its organisation for a scoped grant, were accepted then: a
  // suspended coordinator's invitation confers nothing (ruling 61).
  let standing = if while_organisation_out {
    crate::grants::holder_accepted_at(&grant.holder, at)?
  } else {
    crate::grants::in_standing_at(&grant, at)?
  };
  if !standing {
    return Ok(false);
  }
  // Consent is judged when the grant was written, but never later than `at`: the
  // grant's timestamp is its author's to write, and a reader judging a status at `at`
  // must ask only about earlier moments, or the walk could come back to itself.
  consented(&grant, record.action().timestamp().min(at), depth)
}

/// Whether a grant counted at `at`: not revoked by then, its holder and organisation
/// accepted then, and consented to up the chain (ruling 61).
pub(crate) fn grant_counted_at(grant: &ActionHash, at: Timestamp, while_organisation_out: bool) -> ExternResult<bool> {
  grant_counted_as(grant, at, 1, while_organisation_out)
}

/// The consent rule for one grant written at `written`, `depth` invitations below
/// the grant a reader asked about.
fn consented(grant: &RoleGrant, written: Timestamp, depth: usize) -> ExternResult<bool> {
  match &grant.authority {
    Authority::Progenitor { .. } => Ok(true),
    Authority::Grant(parent) => {
      if grant.parsed_role() == Ok(Role::OrgCoordinator) && !held_by_the_creator(grant)? {
        return Ok(false);
      }
      // The holder's own grants have their parents walked by `grants_of`; an
      // inviter's grant, further up, is walked here.
      if depth == 0 {
        Ok(true)
      } else {
        inviter_grant_counted(parent, written, depth + 1)
      }
    }
    Authority::Invitation { invitation, .. } => {
      let Some((invitation, invited_at)) = open_at_with_time(invitation, written)? else {
        return Ok(false);
      };
      // Never later than the moment being judged: an invitation's timestamp is its
      // author's to write, and could be set after the acceptance.
      let invited_at = invited_at.min(written);
      // Spent by a removal between the invitation and its acceptance.
      if ended_since_invited(&invitation, invited_at, written)? {
        return Ok(false);
      }
      inviter_grant_counted(&invitation.grant, invited_at, depth + 1)
    }
  }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct InvitationOpenInput {
  pub invitation: ActionHash,
  pub at: Timestamp,
}

/// Whether an invitation was still open at a moment: for `users_organizations`,
/// which counts a member link accepted from an invitation only if it was.
#[hdk_extern]
pub fn invitation_was_open(input: InvitationOpenInput) -> ExternResult<bool> {
  let Some((invitation, invited_at)) = open_at_with_time(&input.invitation, input.at)? else {
    return Ok(false);
  };
  inviter_grant_counted(&invitation.grant, invited_at, 1)
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct GrantAtInput {
  pub grant: ActionHash,
  pub at: Timestamp,
}

/// Whether a grant was consented to when it was accepted and was still unrevoked at
/// `at`, when a member link carrying it was written. For `users_organizations`: a
/// coordinator's membership survives the role being revoked later (the link was
/// written while it stood), but a link written after the revocation counts nothing on
/// it, so a former coordinator does not rejoin on their old grant.
#[hdk_extern]
pub fn grant_stood_when_linked(input: GrantAtInput) -> ExternResult<bool> {
  let Some(record) = get(input.grant.clone(), GetOptions::default())? else {
    return Ok(false);
  };
  let Ok(Some(grant)) = record.entry().to_app_option::<RoleGrant>() else {
    return Ok(false);
  };
  let revocations = get_links(
    LinkQuery::new(
      input.grant.clone(),
      LinkTypes::GrantRevocations
        .try_into_filter()
        .map_err(|e| CommonError::LinkError(e.to_string()))?,
    ),
    GetStrategy::Network,
  )?;
  if revocations.iter().any(|link| link.timestamp <= input.at) {
    return Ok(false);
  }
  // Consent strictly before the link: a removal or link may share its timestamp with
  // the grant it cites (one chain allows equal timestamps), and the consent walk can
  // come back here through `ended_since_invited`; strictly earlier each time, it ends.
  let before = Timestamp::from_micros(input.at.as_micros().saturating_sub(1));
  accepted_in_time(&input.grant, &grant, Some(before))
}

/// For the grant readers: whether a grant counts as consented to (ruling 46).
///
/// - A grant accepted from an invitation counts only if the invitation was open
///   when the grant was written, and the inviter's grant counted when the
///   invitation was written, up the chain ([`inviter_grant_counted`]).
/// - A coordinator grant written by someone else counts only when it is the one
///   an approval writes: for the organisation's own creator, whose proposal was the
///   consent. One a coordinator, steward or administrator wrote for anyone else
///   (with a modified client: no call does it) confers nothing.
/// - Every other grant passes: the progenitor's root, and member grants issued on
///   acceptance.
///
/// `ceiling`, when given, is the moment the caller is judging: consent is never asked
/// about a later one, whatever the grant's own timestamp says.
pub fn accepted_in_time(grant_hash: &ActionHash, grant: &RoleGrant, ceiling: Option<Timestamp>) -> ExternResult<bool> {
  if let Authority::Grant(_) | Authority::Progenitor { .. } = &grant.authority {
    return consented(grant, Timestamp::from_micros(0), 0);
  }
  let Some(record) = get(grant_hash.clone(), GetOptions::default())? else {
    return Ok(false);
  };
  let written = record.action().timestamp();
  consented(grant, ceiling.map_or(written, |ceiling| written.min(ceiling)), 0)
}

/// Whether a coordinator grant's holder is a device of the person who created the
/// organisation it names.
fn held_by_the_creator(grant: &RoleGrant) -> ExternResult<bool> {
  let Some(organization) = &grant.scope else {
    return Ok(false);
  };
  let Some(record) = get(organization.clone(), GetOptions::default())? else {
    return Ok(false);
  };
  let user_of = |agent: AgentPubKey| -> ExternResult<Option<AnyLinkableHash>> {
    Ok(crate::external_calls::get_agent_user(agent)?.into_iter().next().map(|link| link.target))
  };
  let creator = user_of(record.action().author().clone())?;
  Ok(creator.is_some() && creator == user_of(grant.holder.clone())?)
}

/// The invitations made to the caller that are still open and that this device
/// has not accepted.
#[hdk_extern]
pub fn get_my_invitations(_: ()) -> ExternResult<Vec<InvitationView>> {
  let mine = my_device()?;
  let now = sys_time()?;
  let mut open = Vec::new();
  for link in get_links(
    LinkQuery::new(
      mine.user,
      LinkTypes::InvitationsFor
        .try_into_filter()
        .map_err(|e| CommonError::LinkError(e.to_string()))?,
    ),
    GetStrategy::Network,
  )? {
    let Some(hash) = link.target.into_action_hash() else {
      continue;
    };
    if taken_up(&hash)? {
      continue;
    }
    let Some((invitation, invited_at)) = open_at_with_time(&hash, now)? else {
      continue;
    };
    if ended_since_invited(&invitation, invited_at, now)? {
      continue;
    }
    if let Offer::Membership { organization } = &invitation.offer {
      let member: bool = external_local_call(
        "am_i_member_of",
        "users_organizations",
        organization.clone(),
      )?;
      if member {
        continue;
      }
    }
    let organization_name = match offer_organization(&invitation.offer) {
      Some(organization) => organization_name(&organization)?,
      None => None,
    };
    open.push(InvitationView {
      hash,
      invitation,
      inviter: link.author,
      at: link.timestamp,
      organization_name,
    });
  }
  Ok(open)
}

/// Takes up an invitation made to the caller: writes their own grant from it,
/// with the links that go with the role, or their membership link.
#[hdk_extern]
pub fn accept_invitation(invitation_hash: ActionHash) -> ExternResult<bool> {
  let now = sys_time()?;
  let (invitation, invited_at) =
    open_at_with_time(&invitation_hash, now)?.ok_or(AdministrationError::InvitationNotOpen)?;
  if taken_up(&invitation_hash)? {
    return Err(AdministrationError::InvitationTakenUp.into());
  }
  if ended_since_invited(&invitation, invited_at, now)? {
    return Err(AdministrationError::InvitationPredatesRemoval.into());
  }
  let mine = my_device()?;
  if mine.user != invitation.invitee {
    return Err(AdministrationError::Unauthorized.into());
  }
  // A member who is not accepted now (pending, suspended, rejected) accepts no
  // invitation, a role least of all.
  if !crate::status::check_if_entity_is_accepted(utils::EntityActionHash {
    entity_original_action_hash: utils::OriginalActionHash(mine.user.clone()),
    entity: "users".to_string(),
  })? {
    return Err(AdministrationError::EntityNotAccepted("user".to_string()).into());
  }
  let me = agent_info()?.agent_initial_pubkey;
  match invitation.offer {
    Offer::Role { role, scope } => {
      let role: Role = role.parse().map_err(|_| AdministrationError::UnknownRole(role.clone()))?;
      let grant = write_grant(
        role,
        me.clone(),
        scope.clone(),
        Authority::Invitation {
          invitation: invitation_hash.clone(),
          device: mine.device.clone(),
        },
      )?;
      match role {
        Role::Admin => {
          // The roster links, as `add_administrator` writes them: the holder
          // wrote the grant, so the holder writes the links that carry it.
          let path = Path::from("network.administrators");
          create_link(me.clone(), path.path_entry_hash()?, LinkTypes::AgentAdministrators, grant_tag(&grant))?;
          if !crate::administration::check_if_entity_is_administrator(utils::EntityActionHash {
            entity_original_action_hash: utils::OriginalActionHash(mine.user.clone()),
            entity: "network".to_string(),
          })? {
            create_link(
              path.path_entry_hash()?,
              mine.user.clone(),
              LinkTypes::AllAdministrators,
              grant_tag(&grant),
            )?;
          }
        }
        Role::OrgCoordinator => {
          let organization = scope.ok_or(AdministrationError::CoordinatorRoleNeedsOrganisation)?;
          let _: bool = external_local_call(
            "link_accepted_coordinator",
            "users_organizations",
            AcceptedInput {
              invitation: invitation_hash,
              organization,
              device: mine.device,
              grant: Some(grant),
            },
          )?;
        }
        Role::Steward | Role::Member => {}
      }
    }
    Offer::Membership { organization } => {
      let _: bool = external_local_call(
        "accept_membership",
        "users_organizations",
        AcceptedInput {
          invitation: invitation_hash,
          organization,
          device: mine.device,
          grant: None,
        },
      )?;
    }
  }
  Ok(true)
}
