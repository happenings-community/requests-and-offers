use hdk::prelude::*;
use users_organizations_integrity::*;
use utils::{
  errors::{AdministrationError, CommonError, OrganizationsError, UsersError},
  find_original_action_hash,
  grants::{
    can_i, grant_from_tag, grant_tag, invitation_from_tag, invitation_tag, require_grant, Ability, RevokeRolesOfInput,
    Role,
  },
  resolve_chain_root, EntityActionHash, OriginalActionHash, OrganizationContactInput,
  OrganizationUserInput, PreviousActionHash,
};

use crate::{
  administration::get_organization_status_link,
  external_calls::{
    check_if_entity_is_accepted, create_status, delete_status, get_accepted_entities, invite,
    revoke_roles_of, AcceptedInput, InvitationOpenInput, InviteInput, MyDevice, Offer,
  },
  user::{get_agent_user, get_latest_user, get_user_agents},
};

/// The caller's grant for an organisation ability: a coordinator grant for it, or a
/// steward's or an administrator's grant (rulings 27, 45). `NotCoordinator` otherwise,
/// as before.
fn require_on(ability: Ability, organization: &ActionHash) -> ExternResult<ActionHash> {
  can_i(ability, Some(organization.clone()))?
    .ok_or_else(|| OrganizationsError::NotCoordinator.into())
}

/// An organisation's links of one membership type that no removal names (ruling 47).
fn current_links(organization: ActionHash, link_type: LinkTypes) -> ExternResult<Vec<Link>> {
  let filter = link_type
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(LinkQuery::new(organization.clone(), filter), GetStrategy::Network)?;
  let removed = removed_links(organization)?;
  Ok(links.into_iter().filter(|link| !removed.contains(&link.create_link_hash)).collect())
}

/// Whether a removal counts: a leaving (validation checked its device proof), or one
/// on a grant that still stood when the removal was written. Validation sees only that
/// the grant covered the act, not a revocation or whether it was consented to, so a
/// former coordinator's removal on their revoked grant is valid and ends nothing
/// (Soushi, 30 December, on #697: readers ask whether a grant stood, everywhere).
fn removal_counts(removal: &Removal, written_at: Timestamp) -> ExternResult<bool> {
  match &removal.grant {
    None => Ok(true),
    Some(grant) => utils::external_local_call::<_, bool>(
      "grant_stood_when_linked",
      "administration",
      GrantAtInput { grant: grant.clone(), at: written_at },
    ),
  }
}

/// The member, coordinator and contact links of an organisation that a counted removal
/// names. An `OrganizationRemovals` link validates only when its removal does, so every
/// removal reached here is valid; [`removal_counts`] decides whether it ends anything.
fn removed_links(organization: ActionHash) -> ExternResult<std::collections::HashSet<ActionHash>> {
  let filter = LinkTypes::OrganizationRemovals
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let mut removed = std::collections::HashSet::new();
  for link in get_links(LinkQuery::new(organization, filter), GetStrategy::Network)? {
    let Some(hash) = link.target.into_action_hash() else {
      continue;
    };
    if let Some(record) = get(hash, GetOptions::default())? {
      if let Ok(Some(removal)) = record.entry().to_app_option::<Removal>() {
        if removal_counts(&removal, record.action().timestamp())? {
          removed.insert(removal.link);
        }
      }
    }
  }
  Ok(removed)
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MembershipEndedInput {
  pub organization: ActionHash,
  pub member: ActionHash,
  pub since: Timestamp,
  pub until: Timestamp,
}

/// Whether `member`'s membership of `organization` was ended, by a removal or by
/// leaving, after `since` and at or before `until`. An invitation into an organisation
/// written before its invitee was removed is spent with the removal: they return only
/// by a new invitation (Soushi, 30 December, on #697).
#[hdk_extern]
pub fn membership_ended_between(input: MembershipEndedInput) -> ExternResult<bool> {
  membership_ended(&input.organization, &input.member, input.since, input.until)
}

fn membership_ended(organization: &ActionHash, member: &ActionHash, since: Timestamp, until: Timestamp) -> ExternResult<bool> {
  let members = ScopedLinkType::try_from(LinkTypes::OrganizationMembers)?;
  let filter = LinkTypes::OrganizationRemovals
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  for link in get_links(LinkQuery::new(organization.clone(), filter), GetStrategy::Network)? {
    // The removals link is written with its removal, so its timestamp narrows the
    // window before the removal is fetched; the removal's own decides.
    if link.timestamp <= since {
      continue;
    }
    let Some(hash) = link.target.into_action_hash() else {
      continue;
    };
    let Some(record) = get(hash, GetOptions::default())? else {
      continue;
    };
    let at = record.action().timestamp();
    if at <= since || at > until {
      continue;
    }
    let Ok(Some(removal)) = record.entry().to_app_option::<Removal>() else {
      continue;
    };
    if !removal_counts(&removal, at)? {
      continue;
    }
    let Some(removed) = get(removal.link, GetOptions::default())? else {
      continue;
    };
    if let ActionData::CreateLink(removed) = &removed.action().data {
      if removed.zome_index == members.zome_index
        && removed.link_type == members.zome_type
        && removed.target_address.clone().into_action_hash().as_ref() == Some(member)
      {
        return Ok(true);
      }
    }
  }
  Ok(false)
}

/// Ends a member, coordinator or contact link with a removal record, on the caller's
/// grant (ruling 47). The link stays; readers leave it out.
fn remove_link(
  organization: &ActionHash,
  link: &Link,
  grant: ActionHash,
  reason: Option<String>,
) -> ExternResult<()> {
  write_removal(organization, link, Some(grant), None, reason)
}

/// Ends the caller's own link: leaving needs no grant, only the device proof that
/// the person the link points at is the caller.
fn leave_link(organization: &ActionHash, link: &Link, person: &ActionHash) -> ExternResult<()> {
  let device = my_device_link(person)?;
  write_removal(organization, link, None, Some(device), None)
}

fn write_removal(
  organization: &ActionHash,
  link: &Link,
  grant: Option<ActionHash>,
  device: Option<ActionHash>,
  reason: Option<String>,
) -> ExternResult<()> {
  let removal = create_entry(&EntryTypes::Removal(Removal {
    link: link.create_link_hash.clone(),
    grant,
    device,
    reason,
  }))?;
  create_link(organization.clone(), removal, LinkTypes::OrganizationRemovals, ())?;
  Ok(())
}

/// The `UserAgents` link from `person` to the calling key: the device proof an
/// invitation's acceptance or a leaving carries.
pub fn my_device_link(person: &ActionHash) -> ExternResult<ActionHash> {
  let me = AnyLinkableHash::from(agent_info()?.agent_initial_pubkey);
  let filter = LinkTypes::UserAgents
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  get_links(LinkQuery::new(person.clone(), filter), GetStrategy::Network)?
    .into_iter()
    .find(|link| link.target == me)
    .map(|link| link.create_link_hash)
    .ok_or(CommonError::LinkNotFound("this device's UserAgents".to_string()).into())
}

#[hdk_extern]
pub fn create_organization(organization: Organization) -> ExternResult<Record> {
  let user_links = get_agent_user(agent_info()?.agent_initial_pubkey)?;
  if user_links.is_empty() {
    return Err(UsersError::UserProfileRequired.into());
  }

  // A new organisation rests on no grant, whatever the client sent.
  let mut organization = organization;
  organization.grant = None;

  let organization_hash = create_entry(&EntryTypes::Organization(organization.clone()))?;
  let record = get(organization_hash.clone(), GetOptions::default())?
    .ok_or(CommonError::EntryNotFound("organization".to_string()))?;

  let path = Path::from("organizations");
  create_link(
    path.path_entry_hash()?,
    organization_hash.clone(),
    LinkTypes::AllOrganizations,
    (),
  )?;

  let created_status_record = create_status(organization_hash.clone())?;

  create_link(
    organization_hash.clone(),
    created_status_record.action_address().clone(),
    LinkTypes::OrganizationStatus,
    (),
  )?;

  // The applicant finds their application here while it is pending. Membership and
  // coordination come with approval: an organisation follows the same process as a
  // member, and the approval is what makes its creator coordinator (Sam, 18 October).
  create_link(
    user_links[0].target.clone(),
    organization_hash,
    LinkTypes::UserOrganizations,
    (),
  )?;

  Ok(record)
}

/// Input for `register_approved_coordinator`, from the administration zome.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ApprovedCoordinatorInput {
  pub organization_original_action_hash: ActionHash,
  pub user_original_action_hash: ActionHash,
}

/// The links an approval writes: the creator becomes a member and a coordinator of the
/// organisation. Called by `update_entity_status` in the approver's cell, after it has
/// written the creator's coordinator grant. Each link carries the approver's own grant
/// in its tag, an admin grant or a steward's, which is what their validator accepts;
/// a caller with neither is refused.
#[hdk_extern]
pub fn register_approved_coordinator(input: ApprovedCoordinatorInput) -> ExternResult<bool> {
  // An approver's call only: a grant that may change a status. A coordinator adds
  // people by invitation (`invite_member_to_organization`,
  // `invite_coordinator_to_organization`), which the person accepts themselves.
  let grant = require_grant(Ability::ChangeStatus, None)?;
  let pair = OrganizationUserInput {
    organization_original_action_hash: OriginalActionHash(
      input.organization_original_action_hash.clone(),
    ),
    user_original_action_hash: OriginalActionHash(input.user_original_action_hash.clone()),
  };
  if !is_organization_member(pair.clone())? {
    create_link(
      input.organization_original_action_hash.clone(),
      input.user_original_action_hash.clone(),
      LinkTypes::OrganizationMembers,
      grant_tag(&grant),
    )?;
    let listed = get_user_organizations_links(input.user_original_action_hash.clone())?
      .iter()
      .any(|link| {
        link.target.clone().into_action_hash() == Some(input.organization_original_action_hash.clone())
      });
    if !listed {
      create_link(
        input.user_original_action_hash.clone(),
        input.organization_original_action_hash.clone(),
        LinkTypes::UserOrganizations,
        (),
      )?;
    }
  }
  if !is_linked_coordinator(&pair)? {
    create_link(
      input.organization_original_action_hash,
      input.user_original_action_hash,
      LinkTypes::OrganizationCoordinators,
      grant_tag(&grant),
    )?;
  }
  Ok(true)
}

#[hdk_extern]
pub fn get_latest_organization_record(
  original_action_hash: ActionHash,
) -> ExternResult<Option<Record>> {
  // A client may hold a revision: the update links hang off the chain root, and from a
  // revision none are found, so the revision came back as if it were the latest (#229).
  let original_action_hash = resolve_chain_root(original_action_hash);
  let link_type_filter = LinkTypes::OrganizationUpdates
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(
    LinkQuery::new(original_action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  // The newest revision whose author counted when they wrote it (ruling 61): an edit
  // written past the app by someone suspended, revoked or no longer a coordinator is
  // valid but not shown. The original create always stands.
  let revisions: Vec<ActionHash> = links.into_iter().filter_map(|link| link.target.into_action_hash()).collect();
  let mut dated = Vec::with_capacity(revisions.len());
  for hash in revisions {
    if let Some(record) = get(hash, GetOptions::default())? {
      dated.push(record);
    }
  }
  dated.sort_by_key(|record| std::cmp::Reverse(record.action().timestamp()));
  let creator = get(original_action_hash.clone(), GetOptions::default())?.map(|r| r.action().author().clone());
  for record in dated {
    if revision_counted(&original_action_hash, creator.as_ref(), &record)? {
      return Ok(Some(record));
    }
  }
  get(original_action_hash, GetOptions::default())
}

/// Whether a revision of an organisation counts for its readers (ruling 61). One
/// carrying a grant counts if its author held that grant, in standing, when they
/// wrote it. One without a grant is its creator editing a proposal, which counts
/// only while the organisation had not had a coordinator: the app's own rule
/// (`update_organization`), which validation cannot see.
fn revision_counted(root: &ActionHash, creator: Option<&AgentPubKey>, record: &Record) -> ExternResult<bool> {
  let Ok(Some(organization)) = record.entry().to_app_option::<Organization>() else {
    return Ok(false);
  };
  let author = record.action().author();
  let at = record.action().timestamp();
  match organization.grant {
    Some(grant) => utils::grants::author_counted_at(&grant, author, at),
    None => {
      if Some(author) != creator {
        return Ok(false);
      }
      let filter = LinkTypes::OrganizationCoordinators
        .try_into_filter()
        .map_err(|e| CommonError::LinkError(e.to_string()))?;
      let seated_by_then = get_links(LinkQuery::new(root.clone(), filter), GetStrategy::Network)?
        .iter()
        .any(|link| link.timestamp <= at);
      Ok(!seated_by_then)
    }
  }
}

#[hdk_extern]
pub fn get_latest_organization(original_action_hash: ActionHash) -> ExternResult<Organization> {
  let latest_organization_record = get_latest_organization_record(original_action_hash)?;
  let latest_organization: Organization = latest_organization_record
    .ok_or(CommonError::EntryNotFound("organization".to_string()))?
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?
    .ok_or::<CommonError>(CommonError::EntryNotFound("organization".to_string()))?;

  Ok(latest_organization)
}

/// Resolves both hashes of a client-supplied pair to their chain roots.
/// Coordinator, member and contact links are anchored at the Create, so a
/// client holding a revision would miss every guard below and anchor its
/// link where nothing reads. Propagates rather than falling back: these are
/// writes behind guards, and a guard looking in the wrong place is worse
/// than a refused call.
fn resolve_org_user_input(input: OrganizationUserInput) -> ExternResult<OrganizationUserInput> {
  Ok(OrganizationUserInput {
    organization_original_action_hash: find_original_action_hash(
      input.organization_original_action_hash.0,
    )?,
    user_original_action_hash: find_original_action_hash(input.user_original_action_hash.0)?,
  })
}

/// Invites a person to be a member of an organisation, on the caller's AddMembers
/// grant (ruling 46). They become a member when they accept.
#[hdk_extern]
pub fn invite_member_to_organization(input: OrganizationUserInput) -> ExternResult<ActionHash> {
  let input = resolve_org_user_input(input)?;
  require_on(Ability::AddMembers, &input.organization_original_action_hash.0)?;
  if !is_organization_accepted(&input.organization_original_action_hash.0)? {
    return Err(AdministrationError::EntityNotAccepted("organization".to_string()).into());
  }
  if is_organization_member(input.clone())? {
    return Err(OrganizationsError::AlreadyMember.into());
  }
  // Only people the network has accepted are invited, as for coordinators.
  if !check_if_entity_is_accepted(EntityActionHash {
    entity_original_action_hash: input.user_original_action_hash.clone(),
    entity: "users".to_string(),
  })? {
    return Err(AdministrationError::EntityNotAccepted("user".to_string()).into());
  }
  invite(InviteInput {
    invitee: input.user_original_action_hash.0,
    offer: Offer::Membership {
      organization: input.organization_original_action_hash.0,
    },
  })
}

/// Writes the caller's member link from an invitation they accepted, carrying the
/// invitation and their device proof, and their own pointer to the organisation.
/// Called by `administration`'s `accept_invitation`.
#[hdk_extern]
pub fn accept_membership(input: AcceptedInput) -> ExternResult<bool> {
  let mine = get_my_device(())?;
  let pair = OrganizationUserInput {
    organization_original_action_hash: OriginalActionHash(input.organization.clone()),
    user_original_action_hash: OriginalActionHash(mine.user.clone()),
  };
  if !is_organization_member(pair)? {
    create_link(
      input.organization.clone(),
      mine.user.clone(),
      LinkTypes::OrganizationMembers,
      invitation_tag(&input.invitation, &input.device),
    )?;
  }
  point_to_organization(&mine.user, &input.organization)?;
  Ok(true)
}

/// A person's own pointer to an organisation they belong to, once.
fn point_to_organization(user: &ActionHash, organization: &ActionHash) -> ExternResult<()> {
  let listed = get_user_organizations_links(user.clone())?
    .iter()
    .any(|link| link.target.clone().into_action_hash() == Some(organization.clone()));
  if !listed {
    create_link(user.clone(), organization.clone(), LinkTypes::UserOrganizations, ())?;
  }
  Ok(())
}

/// Whether the caller is a member of an organisation.
#[hdk_extern]
pub fn am_i_member_of(organization: ActionHash) -> ExternResult<bool> {
  let mine = get_my_device(())?;
  is_organization_member(OrganizationUserInput {
    organization_original_action_hash: OriginalActionHash(organization),
    user_original_action_hash: OriginalActionHash(mine.user),
  })
}

/// The caller's User record and the `UserAgents` link that proves this device is
/// theirs: what an acceptance and a leaving carry.
#[hdk_extern]
pub fn get_my_device(_: ()) -> ExternResult<MyDevice> {
  let user = get_agent_user(agent_info()?.agent_initial_pubkey)?
    .first()
    .and_then(|link| link.target.clone().into_action_hash())
    .ok_or(UsersError::UserProfileRequired)?;
  let device = my_device_link(&user)?;
  Ok(MyDevice { user, device })
}

#[hdk_extern]
pub fn get_organization_members_links(
  organization_original_action_hash: ActionHash,
) -> ExternResult<Vec<Link>> {
  // Counted as members: those who consented (ruling 46). Validation lets anyone who
  // may add members write a member link for anyone, since it cannot tell an approval
  // from any other moment, so the read side decides, as for coordinators:
  // - the organisation's creator, whose link an approval writes;
  // - a link the member wrote themselves: from an invitation (counted if it was still
  //   open when they accepted, and if it is the first link to take that invitation up,
  //   removed since or not: an invitation is spent once taken up), or on accepting a
  //   coordinator invitation.
  // A link someone else wrote for anyone but the creator shows no one.
  let creator = creator_user(&organization_original_action_hash)?;
  let every_link = get_links(
    LinkQuery::new(
      organization_original_action_hash.clone(),
      LinkTypes::OrganizationMembers
        .try_into_filter()
        .map_err(|e| CommonError::LinkError(e.to_string()))?,
    ),
    GetStrategy::Network,
  )?;
  let mut counted = Vec::new();
  for link in current_links(organization_original_action_hash.clone(), LinkTypes::OrganizationMembers)? {
    let Some(member) = link.target.clone().into_action_hash() else {
      continue;
    };
    if Some(&member) == creator.as_ref() {
      counted.push(link);
      continue;
    }
    let written_by_them = get_agent_user(link.author.clone())?
      .first()
      .and_then(|l| l.target.clone().into_action_hash())
      == Some(member.clone());
    if !written_by_them {
      continue;
    }
    let consented = if let Ok((invitation, _)) = invitation_from_tag(&link.tag) {
      first_to_take_up(&every_link, &invitation, &link)
        && !removed_since_invited(&organization_original_action_hash, &member, &invitation, link.timestamp)?
        && utils::external_local_call::<_, bool>(
        "invitation_was_open",
        "administration",
        InvitationOpenInput {
          invitation,
          at: link.timestamp,
        },
      )?
    } else {
      // Self-written with a grant: only the coordinator grant for this organisation
      // they gave themselves on accepting, not a network role used to join on their
      // own word; and only if that grant was consented to (one accepted from a
      // withdrawn invitation is valid and confers nothing) and still stood when the
      // link was written. A grant revoked after the link still counts: removing a
      // coordinator ends the role, not the membership. A link written after the
      // revocation counts nothing on it, so a former coordinator does not rejoin.
      let grant_hash = grant_from_tag(&link.tag).ok();
      let for_this_organisation = grant_hash
        .clone()
        .and_then(|grant| get(grant, GetOptions::default()).ok().flatten())
        .and_then(|record| record.entry().to_app_option::<utils::grants::RoleGrant>().ok().flatten())
        .is_some_and(|grant| {
          grant.parsed_role() == Ok(Role::OrgCoordinator)
            && grant.scope.as_ref() == Some(&organization_original_action_hash)
        });
      match grant_hash {
        Some(grant_hash) if for_this_organisation => utils::external_local_call::<_, bool>(
          "grant_stood_when_linked",
          "administration",
          GrantAtInput { grant: grant_hash, at: link.timestamp },
        )?,
        _ => false,
      }
    };
    if consented {
      counted.push(link);
    }
  }
  Ok(counted)
}

/// Whether the member's membership was ended between the invitation and the link
/// that takes it up: an invitation written before a removal is spent with it.
fn removed_since_invited(
  organization: &ActionHash,
  member: &ActionHash,
  invitation: &ActionHash,
  linked_at: Timestamp,
) -> ExternResult<bool> {
  let Some(record) = get(invitation.clone(), GetOptions::default())? else {
    return Ok(true);
  };
  membership_ended(organization, member, record.action().timestamp(), linked_at)
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct GrantAtInput {
  grant: ActionHash,
  at: Timestamp,
}

/// Whether `link` is the earliest member link carrying `invitation`, among every member
/// link of the organisation, removed or not. Only the invitee can write one (validation
/// checks the device proof), so a later one is the same person taking it up again.
fn first_to_take_up(every_link: &[Link], invitation: &ActionHash, link: &Link) -> bool {
  let prefix = invitation.get_raw_39();
  every_link
    .iter()
    .filter(|other| other.tag.0.starts_with(prefix))
    .min_by_key(|other| (other.timestamp, other.create_link_hash.clone()))
    .is_some_and(|first| first.create_link_hash == link.create_link_hash)
}

/// The User record of the person who created an organisation, if it can be read.
fn creator_user(organization: &ActionHash) -> ExternResult<Option<ActionHash>> {
  let Some(record) = get(organization.clone(), GetOptions::default())? else {
    return Ok(None);
  };
  Ok(get_agent_user(record.action().author().clone())?
    .first()
    .and_then(|link| link.target.clone().into_action_hash()))
}

#[hdk_extern]
pub fn get_organization_members(
  organization_original_action_hash: ActionHash,
) -> ExternResult<Vec<User>> {
  let links = get_organization_members_links(organization_original_action_hash.clone())?;

  let users = links
    .into_iter()
    .map(|link| {
      get_latest_user(
        link
          .target
          .clone()
          .into_action_hash()
          .ok_or(CommonError::ActionHashNotFound("user".to_string()))?,
      )
    })
    .collect::<ExternResult<Vec<User>>>()?;

  Ok(users)
}

#[hdk_extern]
pub fn is_organization_member(input: OrganizationUserInput) -> ExternResult<bool> {
  // Check OrganizationMembers links
  let org_member_links =
    get_organization_members_links(input.organization_original_action_hash.0.clone())?;

  let is_org_member = org_member_links.iter().any(|link| {
    link.target.clone().into_action_hash() == Some(input.user_original_action_hash.0.clone())
  });

  // Check UserOrganizations links
  let user_org_links = get_user_organizations_links(input.user_original_action_hash.0.clone())?;

  let is_user_org = user_org_links.iter().any(|link| {
    link.target.clone().into_action_hash() == Some(input.organization_original_action_hash.0.clone())
  });

  // Both links must exist for valid membership
  Ok(is_org_member && is_user_org)
}

#[hdk_extern]
pub fn get_user_organizations_links(
  user_original_action_hash: ActionHash,
) -> ExternResult<Vec<Link>> {
  let link_type_filter = LinkTypes::UserOrganizations
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  get_links(
    LinkQuery::new(user_original_action_hash, link_type_filter),
    GetStrategy::Network,
  )
}

#[hdk_extern]
pub fn get_user_organizations(
  user_original_action_hash: ActionHash,
) -> ExternResult<Vec<Organization>> {
  let links = get_user_organizations_links(user_original_action_hash.clone())?;

  let organizations = links
    .into_iter()
    .map(|link| {
      get_latest_organization(
        link
          .target
          .clone()
          .into_action_hash()
          .ok_or(CommonError::ActionHashNotFound("organization".to_string()))?,
      )
    })
    .collect::<ExternResult<Vec<Organization>>>()?;

  Ok(organizations)
}

/// Invites a person to coordinate an organisation, on the caller's grant that may
/// give the role (ruling 46): a coordinator of it, a steward or an administrator.
/// Someone not yet a member becomes one when they accept. A coordinator who lost
/// their grant is restored the same way.
#[hdk_extern]
pub fn invite_coordinator_to_organization(input: OrganizationUserInput) -> ExternResult<ActionHash> {
  let input = resolve_org_user_input(input)?;
  require_on(Ability::Grant(Role::OrgCoordinator), &input.organization_original_action_hash.0)?;
  if !is_organization_accepted(&input.organization_original_action_hash.0)? {
    return Err(AdministrationError::EntityNotAccepted("organization".to_string()).into());
  }
  if !check_if_entity_is_accepted(EntityActionHash {
    entity_original_action_hash: input.user_original_action_hash.clone(),
    entity: "users".to_string(),
  })? {
    return Err(AdministrationError::EntityNotAccepted("user".to_string()).into());
  }
  // Already a coordinator, on every device: nothing to offer. `Dissolve` is the
  // ability only a live coordinator grant for this organisation covers, so it asks
  // exactly that, where an organisation ability would also answer for a steward or
  // an administrator. A listed coordinator whose grant was revoked is invited back.
  if is_organization_coordinator(input.clone())? {
    let scope = Some(input.organization_original_action_hash.0.clone());
    let mut all_hold = true;
    for agent in get_user_agents(input.user_original_action_hash.0.clone())? {
      let holds: Option<ActionHash> = utils::external_local_call(
        "can",
        "administration",
        utils::grants::CanInput {
          agent,
          ability: Ability::Dissolve,
          scope: scope.clone(),
          while_organisation_out: false,
        },
      )?;
      all_hold &= holds.is_some();
    }
    if all_hold {
      return Err(OrganizationsError::AlreadyCoordinator.into());
    }
  }
  invite(InviteInput {
    invitee: input.user_original_action_hash.0,
    offer: Offer::Role {
      role: Role::OrgCoordinator.to_string(),
      scope: Some(input.organization_original_action_hash.0),
    },
  })
}

/// Writes the links that go with a coordinator role the caller just accepted: their
/// member link if they are not a member, and their coordinator link, both carrying
/// the grant they gave themselves. Called by `administration`'s `accept_invitation`.
#[hdk_extern]
pub fn link_accepted_coordinator(input: AcceptedInput) -> ExternResult<bool> {
  let grant = input
    .grant
    .ok_or(OrganizationsError::CoordinatorRoleWithoutGrant)?;
  let mine = get_my_device(())?;
  let pair = OrganizationUserInput {
    organization_original_action_hash: OriginalActionHash(input.organization.clone()),
    user_original_action_hash: OriginalActionHash(mine.user.clone()),
  };
  if !is_organization_member(pair.clone())? {
    create_link(
      input.organization.clone(),
      mine.user.clone(),
      LinkTypes::OrganizationMembers,
      grant_tag(&grant),
    )?;
  }
  point_to_organization(&mine.user, &input.organization)?;
  if !is_linked_coordinator(&pair)? {
    create_link(
      input.organization,
      mine.user,
      LinkTypes::OrganizationCoordinators,
      grant_tag(&grant),
    )?;
  }
  Ok(true)
}

#[hdk_extern]
pub fn get_organization_coordinators_links(
  organization_original_action_hash: ActionHash,
) -> ExternResult<Vec<Link>> {
  // Shown as coordinators: those who hold the role, by an approval or by accepting
  // an invitation (ruling 46). A link with no counted grant behind it (one a modified
  // client wrote, or one whose grant was revoked on its own) is left out.
  let mut held = Vec::new();
  for link in coordinator_links(organization_original_action_hash.clone())? {
    let Some(user) = link.target.clone().into_action_hash() else {
      continue;
    };
    if holds_coordinator_grant(&user, &organization_original_action_hash)? {
      held.push(link);
    }
  }
  Ok(held)
}

/// An organisation's coordinator links that no removal names, whether or not a
/// counted grant stands behind them: for deciding whether a link is already
/// written, and for finding the one to remove.
fn coordinator_links(organization: ActionHash) -> ExternResult<Vec<Link>> {
  current_links(organization, LinkTypes::OrganizationCoordinators)
}

/// Whether the organisation has ever had a coordinator link, removed ones included.
/// Approval writes the first, so this is "approved at least once": the creator's
/// own powers over a proposal (editing it with no grant, withdrawing it) end there,
/// and do not come back when the last coordinator is removed.
fn ever_had_a_coordinator(organization: &ActionHash) -> ExternResult<bool> {
  let filter = LinkTypes::OrganizationCoordinators
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  Ok(!get_links(LinkQuery::new(organization.clone(), filter), GetStrategy::Network)?.is_empty())
}

/// Whether a person has a coordinator link to the organisation, counted or not.
fn is_linked_coordinator(input: &OrganizationUserInput) -> ExternResult<bool> {
  Ok(coordinator_links(input.organization_original_action_hash.0.clone())?
    .iter()
    .any(|link| link.target.clone().into_action_hash() == Some(input.user_original_action_hash.0.clone())))
}

/// Whether any of a person's devices holds a counted coordinator grant for the
/// organisation. `Dissolve` is covered by a coordinator grant for it and by no
/// network role, so asking `can` for it asks exactly that.
fn holds_coordinator_grant(user: &ActionHash, organization: &ActionHash) -> ExternResult<bool> {
  for agent in get_user_agents(user.clone())? {
    let holds: Option<ActionHash> = utils::external_local_call(
      "can",
      "administration",
      utils::grants::CanInput {
        agent,
        ability: Ability::Dissolve,
        scope: Some(organization.clone()),
        while_organisation_out: false,
      },
    )?;
    if holds.is_some() {
      return Ok(true);
    }
  }
  Ok(false)
}

#[hdk_extern]
pub fn get_organization_coordinators(
  organization_original_action_hash: ActionHash,
) -> ExternResult<Vec<User>> {
  let links = get_organization_coordinators_links(organization_original_action_hash.clone())?;

  let users = links
    .into_iter()
    .map(|link| {
      get_latest_user(
        link
          .target
          .clone()
          .into_action_hash()
          .ok_or(CommonError::ActionHashNotFound("user".to_string()))?,
      )
    })
    .collect::<ExternResult<Vec<User>>>()?;

  Ok(users)
}

#[hdk_extern]
pub fn is_organization_coordinator(input: OrganizationUserInput) -> ExternResult<bool> {
  let links = get_organization_coordinators_links(input.organization_original_action_hash.0.clone())?;

  let is_coordinator = links.into_iter().any(|link| {
    link.target.clone().into_action_hash() == Some(input.user_original_action_hash.0.clone())
  });

  Ok(is_coordinator)
}

// ============================================================================
// ORGANIZATION CONTACTS
// ============================================================================

#[hdk_extern]
pub fn get_organization_contacts_links(
  organization_original_action_hash: ActionHash,
) -> ExternResult<Vec<Link>> {
  // A contact link counts only on a ManageOrganisation grant that stood when it was
  // written: validation cannot see a revocation, so a former coordinator can write
  // one on their revoked grant, and it names no one.
  let mut counted = Vec::new();
  for link in current_links(organization_original_action_hash, LinkTypes::OrganizationContacts)? {
    let Ok(grant) = contact_tag_parts(&link.tag).0 else {
      continue;
    };
    if utils::external_local_call::<_, bool>(
      "grant_stood_when_linked",
      "administration",
      GrantAtInput { grant, at: link.timestamp },
    )? {
      counted.push(link);
    }
  }
  Ok(counted)
}

#[hdk_extern]
pub fn get_organization_contact(
  organization_original_action_hash: ActionHash,
) -> ExternResult<Option<(User, String)>> {
  let links = get_organization_contacts_links(organization_original_action_hash)?;

  if let Some(link) = links.into_iter().next() {
    let user_hash = link
      .target
      .clone()
      .into_action_hash()
      .ok_or(CommonError::ActionHashNotFound("contact user".to_string()))?;

    let user = get_latest_user(user_hash)?;
    let (_, role) = contact_tag_parts(&link.tag);
    let role = String::from_utf8(role.to_vec())
      .map_err(|e| CommonError::InvalidData(format!("Invalid role tag: {e}")))?;

    Ok(Some((user, role)))
  } else {
    Ok(None)
  }
}

#[hdk_extern]
pub fn set_organization_contact(input: OrganizationContactInput) -> ExternResult<bool> {
  let input = OrganizationContactInput {
    organization_original_action_hash: find_original_action_hash(
      input.organization_original_action_hash.0,
    )?,
    user_original_action_hash: find_original_action_hash(input.user_original_action_hash.0)?,
    role: input.role,
  };
  let grant = require_on(Ability::ManageOrganisation, &input.organization_original_action_hash.0)?;

  // Contact must be a coordinator
  if !is_organization_coordinator(OrganizationUserInput {
    organization_original_action_hash: input.organization_original_action_hash.clone(),
    user_original_action_hash: input.user_original_action_hash.clone(),
  })? {
    return Err(OrganizationsError::NotCoordinator.into());
  }

  // Remove any existing contact link (single contact enforcement)
  let existing_links =
    get_organization_contacts_links(input.organization_original_action_hash.0.clone())?;
  for link in existing_links {
    remove_link(&input.organization_original_action_hash.0, &link, grant.clone(), None)?;
  }

  create_link(
    input.organization_original_action_hash.0,
    input.user_original_action_hash.0,
    LinkTypes::OrganizationContacts,
    contact_tag(&grant, &input.role),
  )?;

  Ok(true)
}

#[hdk_extern]
pub fn remove_organization_contact(
  organization_original_action_hash: ActionHash,
) -> ExternResult<bool> {
  let grant = require_on(Ability::ManageOrganisation, &organization_original_action_hash)?;

  let links = get_organization_contacts_links(organization_original_action_hash.clone())?;
  if links.is_empty() {
    return Err(OrganizationsError::NotContact.into());
  }

  for link in links {
    remove_link(&organization_original_action_hash, &link, grant.clone(), None)?;
  }

  Ok(true)
}

#[hdk_extern]
pub fn is_organization_contact(input: OrganizationUserInput) -> ExternResult<bool> {
  let links = get_organization_contacts_links(input.organization_original_action_hash.0)?;

  let is_contact = links.into_iter().any(|link| {
    link.target.clone().into_action_hash() == Some(input.user_original_action_hash.0.clone())
  });

  Ok(is_contact)
}

#[hdk_extern]
pub fn check_if_agent_is_organization_coordinator(
  organization_original_action_hash: ActionHash,
) -> ExternResult<bool> {
  let agent_user_links = get_agent_user(agent_info()?.agent_initial_pubkey)?;
  if agent_user_links.is_empty() {
    return Err(UsersError::UserProfileRequired.into());
  }

  let agent_user_action_hash = agent_user_links[0]
    .target
    .clone()
    .into_action_hash()
    .ok_or(CommonError::ActionHashNotFound("user".to_string()))?;

  is_organization_coordinator(
    OrganizationUserInput {
      organization_original_action_hash: OriginalActionHash(organization_original_action_hash),
      user_original_action_hash: OriginalActionHash(agent_user_action_hash),
    }
    .clone(),
  )
}

#[hdk_extern]
pub fn leave_organization(original_action_hash: ActionHash) -> ExternResult<bool> {
  let agent_info = agent_info()?;
  let agent_user_links = get_agent_user(agent_info.agent_initial_pubkey.clone())?;

  if agent_user_links.is_empty() {
    return Err(UsersError::UserProfileRequired.into());
  }

  let agent_user_action_hash = agent_user_links[0]
    .target
    .clone()
    .into_action_hash()
    .ok_or(CommonError::ActionHashNotFound("user".to_string()))?;

  let organization_user = OrganizationUserInput {
    organization_original_action_hash: OriginalActionHash(original_action_hash.clone()),
    user_original_action_hash: OriginalActionHash(agent_user_action_hash.clone()),
  };

  let is_member = is_organization_member(organization_user.clone())?;

  if !is_member {
    return Err(OrganizationsError::NotMember.into());
  }

  // Check coordinator status first
  let is_coordinator = is_organization_coordinator(organization_user.clone())?;
  if is_coordinator {
    let coordinator_links = get_organization_coordinators_links(original_action_hash.clone())?;
    if coordinator_links.len() <= 1 {
      return Err(OrganizationsError::LastCoordinator.into());
    }
    // Remove coordinator status first if not the last coordinator
    remove_organization_coordinator(organization_user.clone())?;
  }

  // Remove contact link if this member is the contact
  let contact_links = get_organization_contacts_links(original_action_hash.clone())?;
  for link in contact_links {
    if link.target.clone().into_action_hash() == Some(agent_user_action_hash.clone()) {
      leave_link(&original_action_hash, &link, &agent_user_action_hash)?;
    }
  }

  // Get both sets of links before deleting anything
  let user_organizations_links = get_user_organizations_links(agent_user_action_hash.clone())?;
  let organization_members_links = get_organization_members_links(original_action_hash.clone())?;

  // Delete UserOrganizations link
  for link in user_organizations_links {
    if let Some(hash) = link.target.clone().into_action_hash() {
      if hash == original_action_hash {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  // End each of the leaver's OrganizationMembers links with their own removal: they
  // may hold more than one, and any left would keep them a member.
  let mut others = 0;
  for link in organization_members_links {
    if link.target.clone().into_action_hash() == Some(agent_user_action_hash.clone()) {
      leave_link(&original_action_hash, &link, &agent_user_action_hash)?;
    } else {
      others += 1;
    }
  }

  // The last member leaving deletes the organisation only while it is a proposal its
  // creator may still withdraw (ruling 32). An organisation that has had a coordinator
  // is never deleted: it stays, with no members, for a steward or an administrator to
  // close. (Its last coordinator can be removed only by one of them, so the last
  // member can be someone who no longer coordinates.)
  if others == 0 && require_withdrawable(&original_action_hash).is_ok() {
    delete_organization(original_action_hash)?;
  }

  Ok(true)
}

#[hdk_extern]
pub fn remove_organization_member(input: OrganizationUserInput) -> ExternResult<ActionHash> {
  let grant = require_on(Ability::RemoveMembers, &input.organization_original_action_hash.0)?;

  if !is_organization_accepted(&input.organization_original_action_hash.0)? {
    return Err(AdministrationError::EntityNotAccepted("organization".to_string()).into());
  }

  if !is_organization_member(input.clone())? {
    return Err(OrganizationsError::NotMember.into());
  }

  if is_organization_coordinator(input.clone())? {
    return Err(OrganizationsError::AlreadyCoordinator.into());
  }

  // Remove contact link if this member is the contact
  let contact_links =
    get_organization_contacts_links(input.organization_original_action_hash.0.clone())?;
  for link in contact_links {
    if link.target.clone().into_action_hash() == Some(input.user_original_action_hash.0.clone()) {
      let contact_grant =
        require_on(Ability::ManageOrganisation, &input.organization_original_action_hash.0)?;
      remove_link(&input.organization_original_action_hash.0, &link, contact_grant, None)?;
    }
  }

  // Someone can hold more than one member link (the app writes one per person, but a
  // second device can accept a coordinator invitation before it sees the membership):
  // a removal names one link, so each of theirs gets its own, or the other would keep
  // them a member.
  let (theirs, others): (Vec<Link>, Vec<Link>) =
    get_organization_members_links(input.organization_original_action_hash.0.clone())?
      .into_iter()
      .partition(|link| {
        link.target.clone().into_action_hash() == Some(input.user_original_action_hash.0.clone())
      });
  if others.is_empty() {
    return Err(OrganizationsError::LastMember.into());
  }
  if theirs.is_empty() {
    return Err(CommonError::LinkNotFound("member".to_string()).into());
  }
  for link in &theirs {
    remove_link(&input.organization_original_action_hash.0, link, grant.clone(), None)?;
  }

  let user_organizations_links =
    get_user_organizations_links(input.user_original_action_hash.0.clone())?;
  let this_user_organizations_link = user_organizations_links.into_iter().find(|link| {
    link.target.clone().into_action_hash() == Some(input.organization_original_action_hash.0.clone())
  });

  if this_user_organizations_link.is_none() {
    return Err(CommonError::LinkNotFound("member".to_string()).into());
  }

  delete_link(
    this_user_organizations_link.unwrap().create_link_hash,
    GetOptions::default(),
  )
}

#[hdk_extern]
pub fn remove_organization_coordinator(input: OrganizationUserInput) -> ExternResult<bool> {
  // Removal stays with whoever could grant (ruling 37).
  let grant =
    require_on(Ability::Grant(Role::OrgCoordinator), &input.organization_original_action_hash.0)?;

  if !is_organization_accepted(&input.organization_original_action_hash.0)? {
    return Err(AdministrationError::EntityNotAccepted("organization".to_string()).into());
  }

  if !is_linked_coordinator(&input)? {
    return Err(OrganizationsError::NotCoordinator.into());
  }

  // A coordinator does not remove the last coordinator who holds the role: an
  // organisation is not left without one by its own people. A steward or an
  // administrator may (rulings 45, 47): they hold every organisation ability, so
  // they steward it until a new coordinator accepts an invitation, or suspend it.
  // The interface says so before they confirm. One listed with no counted grant
  // behind them can always be removed, since that leaves the holders as they are.
  let held_coordinators =
    get_organization_coordinators_links(input.organization_original_action_hash.0.clone())?;
  let removing_a_holder = held_coordinators
    .iter()
    .any(|link| link.target.clone().into_action_hash() == Some(input.user_original_action_hash.0.clone()));
  let as_network_role = can_i(Ability::ChangeStatus, None)?.is_some();
  if removing_a_holder && held_coordinators.len() <= 1 && !as_network_role {
    return Err(OrganizationsError::LastCoordinator.into());
  }

  let link = coordinator_links(input.organization_original_action_hash.0.clone())?
    .into_iter()
    .find(|link| {
      link.target.clone().into_action_hash() == Some(input.user_original_action_hash.0.clone())
    })
    .ok_or(CommonError::LinkNotFound("coordinator".to_string()))?;

  // The removal first: it counts only on a grant that stood when it was written, and
  // a coordinator leaving removes themselves on their own grant, which goes next.
  remove_link(&input.organization_original_action_hash.0, &link, grant, None)?;

  // Their coordinator grants go with the link; what they did as coordinator stands.
  for agent in get_user_agents(input.user_original_action_hash.0.clone())? {
    revoke_roles_of(RevokeRolesOfInput {
      holder: agent,
      role: Role::OrgCoordinator,
      scope: Some(input.organization_original_action_hash.0.clone()),
      reason: "removed as coordinator".to_string(),
    })?;
  }

  Ok(true)
}

/// Helper function to check if an organization's status is "accepted"
pub fn is_organization_accepted(
  organization_original_action_hash: &ActionHash,
) -> ExternResult<bool> {
  check_if_entity_is_accepted(EntityActionHash {
    entity_original_action_hash: OriginalActionHash(organization_original_action_hash.clone()),
    entity: "organizations".to_string(),
  })
}

#[derive(Serialize, Deserialize, Debug)]
pub struct UpdateOrganizationInput {
  pub original_action_hash: OriginalActionHash,
  pub previous_action_hash: PreviousActionHash,
  pub updated_organization: Organization,
}

#[hdk_extern]
pub fn update_organization(input: UpdateOrganizationInput) -> ExternResult<Record> {
  // The client's original may be a revision; the guard and the update link
  // both need the Create, and a write must not proceed on a guess.
  let original = find_original_action_hash(input.original_action_hash.0.clone())?;

  // Its creator edits a proposal with no grant until it is first approved, which
  // writes its first coordinator link: removed links count, so a steward or an
  // administrator removing the last coordinator does not hand it back. From then on
  // every edit, the creator's included, carries a coordinator
  // grant for it or an admin grant, so a creator who has stood down or been removed
  // no longer edits it. The grant field is set here, never taken from the client.
  let creator = get(original.0.clone(), GetOptions::default())?
    .ok_or(CommonError::EntryNotFound("organization".to_string()))?
    .action()
    .author()
    .clone();
  let mut updated_organization = input.updated_organization;
  updated_organization.grant = if creator == agent_info()?.agent_initial_pubkey
    && !ever_had_a_coordinator(&original.0)?
  {
    None
  } else {
    Some(require_on(Ability::ManageOrganisation, &original.0)?)
  };

  let updated_organization_hash = update_entry(
    input.previous_action_hash.into(),
    &updated_organization,
  )?;

  create_link(
    original.0,
    updated_organization_hash.clone(),
    LinkTypes::OrganizationUpdates,
    (),
  )?;

  let record = get(updated_organization_hash.clone(), GetOptions::default())?
    .ok_or(CommonError::EntryNotFound("organization".to_string()))?;

  Ok(record)
}

/// Only its creator withdraws an organisation, and only while it is a proposal: one
/// that never had a coordinator. Once approved it is never deleted (ruling 32);
/// closing it is a status, in stewarding step 4. Validation refuses a delete by
/// anyone but the creator; it cannot see an approval, so this check is the app's.
fn require_withdrawable(organization: &ActionHash) -> ExternResult<()> {
  let creator = get(organization.clone(), GetOptions::default())?
    .ok_or(CommonError::EntryNotFound("organization".to_string()))?
    .action()
    .author()
    .clone();
  if creator == agent_info()?.agent_initial_pubkey && !ever_had_a_coordinator(organization)? {
    return Ok(());
  }
  Err(OrganizationsError::NotWithdrawable.into())
}

#[hdk_extern]
pub fn delete_organization(
  organization_original_action_hash: ActionHash,
) -> ExternResult<ActionHash> {
  require_withdrawable(&organization_original_action_hash)?;

  // Only a proposal that never had a coordinator reaches here, so the member and
  // coordinator clean-up below normally finds nothing; it stays until stewarding
  // step 4 replaces it with closing by status (ruling 32). The member, coordinator
  // and contact links are never tombstoned (ruling 47): only each member's own
  // pointer to the organisation goes.
  let mut removed_pointers: Vec<ActionHash> = Vec::new();
  let members_links = get_organization_members_links(organization_original_action_hash.clone())?;
  for link in members_links.clone() {
    let user_hash = link
      .target
      .clone()
      .into_action_hash()
      .ok_or(CommonError::ActionHashNotFound("user".to_string()))?;

    // Delete UserOrganizations link
    let user_organizations_links = get_user_organizations_links(user_hash.clone())?;
    for user_org_link in user_organizations_links {
      if let Some(hash) = user_org_link.target.clone().into_action_hash() {
        if hash == organization_original_action_hash {
          delete_link(user_org_link.create_link_hash.clone(), GetOptions::default())?;
          removed_pointers.push(user_org_link.create_link_hash);
          break;
        }
      }
    }
  }

  // The creator's own pointer to the organisation, written when they proposed
  // it and not a membership: a proposal withdrawn before approval has no other.
  if let Some(my_user) = get_agent_user(agent_info()?.agent_initial_pubkey)?
    .first()
    .and_then(|link| link.target.clone().into_action_hash())
  {
    for link in get_user_organizations_links(my_user)? {
      if link.target.clone().into_action_hash() == Some(organization_original_action_hash.clone())
        && !removed_pointers.contains(&link.create_link_hash)
      {
        delete_link(link.create_link_hash, GetOptions::default())?;
      }
    }
  }

  // Withdraw each coordinator's grant for this organisation; their links stay,
  // never tombstoned. The caller's own agents go last: each revocation rests on
  // the caller's grant, which must still be live when it is written.
  let coordinator_links =
    coordinator_links(organization_original_action_hash.clone())?;
  let me = agent_info()?.agent_initial_pubkey;
  let mut holders = Vec::new();
  for link in coordinator_links {
    if let Some(user) = link.target.clone().into_action_hash() {
      holders.extend(get_user_agents(user)?);
    }
  }
  holders.sort_by_key(|agent| *agent == me);
  for holder in holders {
    revoke_roles_of(RevokeRolesOfInput {
      holder,
      role: Role::OrgCoordinator,
      scope: Some(organization_original_action_hash.clone()),
      reason: "organisation deleted".to_string(),
    })?;
  }

  // Delete organization links
  let link_type_filter = LinkTypes::AllOrganizations
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let all_organizations_links = get_links(
    LinkQuery::new(
      Path::from("organizations").path_entry_hash()?,
      link_type_filter,
    ),
    GetStrategy::Network,
  )?;

  for link in all_organizations_links {
    if let Some(hash) = link.target.clone().into_action_hash() {
      if hash == organization_original_action_hash {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  // Delete status links
  let organization_status_links =
    get_organization_status_link(organization_original_action_hash.clone())?;
  if let Some(link) = organization_status_links {
    delete_link(link.create_link_hash, GetOptions::default())?;
  }

  let organization_status_link = get_accepted_entities(String::from("organizations"))?
    .into_iter()
    .find(|organization_status| {
      organization_status.target.clone().into_action_hash()
        == Some(organization_original_action_hash.clone())
    });

  if let Some(link) = organization_status_link {
    delete_link(link.create_link_hash, GetOptions::default())?;
  }

  // Delete status
  delete_status(EntityActionHash {
    entity_original_action_hash: OriginalActionHash(organization_original_action_hash.clone()),
    entity: String::from("organizations"),
  })?;

  // Finally delete the organization entry
  delete_entry(organization_original_action_hash)
}
