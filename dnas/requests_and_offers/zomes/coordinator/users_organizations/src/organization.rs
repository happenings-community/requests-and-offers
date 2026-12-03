use hdk::prelude::*;
use users_organizations_integrity::*;
use utils::{
  errors::{AdministrationError, CommonError, OrganizationsError, UsersError},
  external_local_call, find_original_action_hash,
  grants::{
    can_i, grant_tag, require_grant, Ability, CanInput, GrantRoleInput, OrganizationAcceptance,
    OrganizationEditInput, RevokeRolesOfInput, Role,
  },
  resolve_chain_root, EntityActionHash, OriginalActionHash, OrganizationContactInput,
  OrganizationUserInput, PreviousActionHash,
};

use crate::{
  administration::get_organization_status_link,
  external_calls::{
    check_if_entity_is_accepted, create_status, delete_status, get_accepted_entities,
    grant_role, revoke_roles_of,
  },
  user::{get_agent_user, get_latest_user, get_user_agents},
};

/// The caller's grant to act on an organisation: a coordinator grant for it, or an admin
/// grant where the organisation has no lists. `NotCoordinator` otherwise, as before.
///
/// On an organisation with lists an administrator moderates and does not coordinate
/// (ruling 20), so the caller needs a seat on its lists. `Dissolve` asks exactly that: a
/// coordinator grant for this organisation covers it and no network role does.
/// Validation refuses an administrator's write anyway (`check_coordinate`); asking here
/// says so before anything is written.
fn require_coordinate(organization: &ActionHash) -> ExternResult<ActionHash> {
  let ability = if has_lists(organization)? {
    Ability::Dissolve
  } else {
    Ability::Coordinate
  };
  can_i(ability, Some(organization.clone()))?
    .ok_or_else(|| OrganizationsError::NotCoordinator.into())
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
  // people through `add_member_to_organization` and `add_coordinator_to_organization`,
  // which check the user and write the grant that goes with the link.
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
  if !is_organization_coordinator(pair)? {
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
  let mut links = get_links(
    LinkQuery::new(original_action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  if has_lists(&original_action_hash)? {
    links = standing_edits(&original_action_hash, links)?;
  }
  let latest_link = links
    .into_iter()
    .max_by(|link_a, link_b| link_a.timestamp.cmp(&link_b.timestamp));
  let latest_organization_hash = match latest_link {
    Some(link) => link
      .target
      .clone()
      .into_action_hash()
      .ok_or(CommonError::ActionHashNotFound("organization".to_string()))?,
    None => original_action_hash.clone(),
  };
  get(latest_organization_hash, GetOptions::default())
}

/// The edits of an organisation with lists that its readers show (spike for #616, Sam,
/// 3 December). Validation lets an organisation's creator edit without a grant at any
/// time, and lets any coordinator grant for it carry an edit, because it can see neither
/// acceptance nor the lists. So readers decide:
/// - an edit without a grant (only its creator can write one) counts while the
///   organisation is not accepted; once it is, only the record a standing acceptance
///   approved counts (`accepted_tag`), so a creator, removed or not, edits from then on
///   through a seat on its lists like anyone else;
/// - an edit carrying a grant counts only if it stands on that grant
///   (`organization_edit_stands`): a coordinator a list has dropped edits nothing after
///   their cut-off, whatever their client writes.
///
/// An edit that does not count is still on the network and still valid; readers pass
/// over it, and the latest record is chosen from the rest.
fn standing_edits(organization: &ActionHash, links: Vec<Link>) -> ExternResult<Vec<Link>> {
  if links.is_empty() {
    return Ok(links);
  }
  let acceptance: OrganizationAcceptance =
    external_local_call("organization_acceptance", "administration", organization.clone())?;
  let mut standing = Vec::new();
  for link in links {
    let Some(edit) = link.target.clone().into_action_hash() else {
      continue;
    };
    let Some(record) = get(edit.clone(), GetOptions::default())? else {
      continue;
    };
    let Ok(Some(entry)) = record.entry().to_app_option::<Organization>() else {
      continue;
    };
    let counts = match entry.grant {
      None => !acceptance.accepted || acceptance.approved.contains(&edit),
      Some(grant) => external_local_call(
        "organization_edit_stands",
        "administration",
        OrganizationEditInput {
          organization: organization.clone(),
          edit: edit.clone(),
          author: record.action().author().clone(),
          grant,
        },
      )?,
    };
    if counts {
      standing.push(link);
    }
  }
  Ok(standing)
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

#[hdk_extern]
pub fn add_member_to_organization(input: OrganizationUserInput) -> ExternResult<bool> {
  let input = resolve_org_user_input(input)?;
  let grant = require_coordinate(&input.organization_original_action_hash.0)?;

  if !is_organization_accepted(&input.organization_original_action_hash.0)? {
    return Err(AdministrationError::EntityNotAccepted("organization".to_string()).into());
  }

  if is_organization_member(input.clone())? {
    return Err(OrganizationsError::AlreadyMember.into());
  }

  create_link(
    input.organization_original_action_hash.0.clone(),
    input.user_original_action_hash.0.clone(),
    LinkTypes::OrganizationMembers,
    grant_tag(&grant),
  )?;

  // The organisation's creator already has this pointer, from proposing it.
  let listed = get_user_organizations_links(input.user_original_action_hash.0.clone())?
    .iter()
    .any(|link| {
      link.target.clone().into_action_hash() == Some(input.organization_original_action_hash.0.clone())
    });
  if !listed {
    create_link(
      input.user_original_action_hash.0.clone(),
      input.organization_original_action_hash.0.clone(),
      LinkTypes::UserOrganizations,
      (),
    )?;
  }

  Ok(true)
}

#[hdk_extern]
pub fn invite_member_to_organization(_input: OrganizationUserInput) -> ExternResult<bool> {
  todo!("invite_member_to_organization"); // Notification needs to be build first
}

#[hdk_extern]
pub fn get_organization_members_links(
  organization_original_action_hash: ActionHash,
) -> ExternResult<Vec<Link>> {
  let link_type_filter = LinkTypes::OrganizationMembers
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  get_links(
    LinkQuery::new(organization_original_action_hash, link_type_filter),
    GetStrategy::Network,
  )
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

#[hdk_extern]
pub fn add_coordinator_to_organization(input: OrganizationUserInput) -> ExternResult<bool> {
  let input = resolve_org_user_input(input)?;
  let grant = require_coordinate(&input.organization_original_action_hash.0)?;

  if !is_organization_accepted(&input.organization_original_action_hash.0)? {
    return Err(AdministrationError::EntityNotAccepted("organization".to_string()).into());
  }

  // Add as member first if not already a member
  if !is_organization_member(input.clone())? {
    add_member_to_organization(input.clone())?;
  }

  let link_type_filter = LinkTypes::UserStatus
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let user_links = get_links(
    LinkQuery::new(input.user_original_action_hash.0.clone(), link_type_filter),
    GetStrategy::Network,
  )?;

  if user_links.is_empty() {
    return Err(CommonError::LinkNotFound("user".to_string()).into());
  }

  if !check_if_entity_is_accepted(EntityActionHash {
    entity_original_action_hash: input.user_original_action_hash.clone(),
    entity: "users".to_string(),
  })? {
    return Err(AdministrationError::EntityNotAccepted("user".to_string()).into());
  }

  // The coordinator's grant, one per agent that does not hold a live one, resting on
  // the caller's: a coordinator grants coordinator for the same organisation, an admin
  // for any. The link may already be there with no grant behind it, where an
  // administrator has revoked the grant on its own: the grant is then written again
  // and the link left as it is, so a sole coordinator who lost theirs can be restored.
  // `Dissolve` is the ability a coordinator grant for this organisation covers and no
  // network role does, so asking `can` for it asks exactly "a live coordinator grant
  // for this organisation", where `Coordinate` would also answer for an administrator.
  let linked = is_organization_coordinator(input.clone())?;
  let scope = Some(input.organization_original_action_hash.0.clone());
  let mut granted = false;
  for agent in get_user_agents(input.user_original_action_hash.0.clone())? {
    let holds: Option<ActionHash> = external_local_call(
      "can",
      "administration",
      CanInput {
        agent: agent.clone(),
        ability: Ability::Dissolve,
        scope: scope.clone(),
      },
    )?;
    if holds.is_none() {
      grant_role(GrantRoleInput {
        role: Role::OrgCoordinator,
        holder: agent,
        scope: scope.clone(),
      })?;
      granted = true;
    }
  }
  if linked && !granted {
    return Err(OrganizationsError::AlreadyCoordinator.into());
  }

  if !linked {
    create_link(
      input.organization_original_action_hash.0,
      input.user_original_action_hash.0,
      LinkTypes::OrganizationCoordinators,
      grant_tag(&grant),
    )?;
  }

  Ok(true)
}

#[hdk_extern]
pub fn invite_coordinator_to_organization(_input: OrganizationUserInput) -> ExternResult<bool> {
  todo!("invite_coordinator_to_organization"); // Notification needs to be build first
}

#[hdk_extern]
pub fn get_organization_coordinators_links(
  organization_original_action_hash: ActionHash,
) -> ExternResult<Vec<Link>> {
  let link_type_filter = LinkTypes::OrganizationCoordinators
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  get_links(
    LinkQuery::new(organization_original_action_hash, link_type_filter),
    GetStrategy::Network,
  )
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
  let link_type_filter = LinkTypes::OrganizationContacts
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  get_links(
    LinkQuery::new(organization_original_action_hash, link_type_filter),
    GetStrategy::Network,
  )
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
    let role = String::from_utf8(link.tag.into_inner())
      .map_err(|e| wasm_error!(WasmErrorInner::Guest(format!("Invalid role tag: {}", e))))?;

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
  require_coordinate(&input.organization_original_action_hash.0)?;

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
    delete_link(link.create_link_hash, GetOptions::default())?;
  }

  create_link(
    input.organization_original_action_hash.0,
    input.user_original_action_hash.0,
    LinkTypes::OrganizationContacts,
    LinkTag::new(input.role.as_bytes().to_vec()),
  )?;

  Ok(true)
}

#[hdk_extern]
pub fn remove_organization_contact(
  organization_original_action_hash: ActionHash,
) -> ExternResult<bool> {
  require_coordinate(&organization_original_action_hash)?;

  let links = get_organization_contacts_links(organization_original_action_hash)?;
  if links.is_empty() {
    return Err(OrganizationsError::NotContact.into());
  }

  for link in links {
    delete_link(link.create_link_hash, GetOptions::default())?;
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
      delete_link(link.create_link_hash, GetOptions::default())?;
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

  // Delete OrganizationMembers link
  for link in organization_members_links.clone() {
    if let Some(hash) = link.target.clone().into_action_hash() {
      if hash == agent_user_action_hash {
        delete_link(link.create_link_hash, GetOptions::default())?;
        break;
      }
    }
  }

  // If this was the last member and we got here (meaning we weren't the last coordinator),
  // delete the organization
  if organization_members_links.len() <= 1 {
    delete_organization(original_action_hash)?;
  }

  Ok(true)
}

#[hdk_extern]
pub fn remove_organization_member(input: OrganizationUserInput) -> ExternResult<ActionHash> {
  require_coordinate(&input.organization_original_action_hash.0)?;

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
      delete_link(link.create_link_hash, GetOptions::default())?;
    }
  }

  let members_links =
    get_organization_members_links(input.organization_original_action_hash.0.clone())?;
  if members_links.len() <= 1 {
    return Err(OrganizationsError::LastMember.into());
  }

  let link = members_links
    .into_iter()
    .find(|link| {
      link.target.clone().into_action_hash() == Some(input.user_original_action_hash.0.clone())
    })
    .ok_or(CommonError::LinkNotFound("member".to_string()))?;

  delete_link(link.create_link_hash, GetOptions::default())?;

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
  // An organisation with lists (spike for #616) removes a coordinator by its next list.
  if has_lists(&input.organization_original_action_hash.0)? {
    return Err(AdministrationError::CoordinatorSeatedByList.into());
  }
  require_coordinate(&input.organization_original_action_hash.0)?;

  if !is_organization_accepted(&input.organization_original_action_hash.0)? {
    return Err(AdministrationError::EntityNotAccepted("organization".to_string()).into());
  }

  if !is_organization_coordinator(input.clone())? {
    return Err(OrganizationsError::NotCoordinator.into());
  }

  let coordinator_links =
    get_organization_coordinators_links(input.organization_original_action_hash.0.clone())?;
  if coordinator_links.len() <= 1 {
    return Err(OrganizationsError::LastCoordinator.into());
  }

  let link = get_organization_coordinators_links(input.organization_original_action_hash.0.clone())?
    .into_iter()
    .find(|link| {
      link.target.clone().into_action_hash() == Some(input.user_original_action_hash.0.clone())
    })
    .ok_or(CommonError::LinkNotFound("coordinator".to_string()))?;

  // Their coordinator grants go with the link; what they did as coordinator stands.
  for agent in get_user_agents(input.user_original_action_hash.0.clone())? {
    revoke_roles_of(RevokeRolesOfInput {
      holder: agent,
      role: Role::OrgCoordinator,
      scope: Some(input.organization_original_action_hash.0.clone()),
      reason: "removed as coordinator".to_string(),
    })?;
  }

  delete_link(link.create_link_hash, GetOptions::default())?;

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

  // Its creator edits a proposal with no grant, while it has no coordinator: approval
  // gives it its first and the last cannot be removed, so that is until it is first
  // approved. From then on every edit, the creator's included, carries a coordinator
  // grant for it or, where it has no lists, an admin grant, so a creator who has stood
  // down or been removed no longer edits it. The grant field is set here, never taken
  // from the client.
  let created = get(original.0.clone(), GetOptions::default())?
    .ok_or(CommonError::EntryNotFound("organization".to_string()))?;
  let creator = created.action().author().clone();
  let mut updated_organization = input.updated_organization;
  // The claim is fixed (spike for #616): carried over from the create, whatever the
  // client sent, as the grant field is set here and never taken from the client.
  let claimed: Organization = created
    .entry()
    .to_app_option()
    .ok()
    .flatten()
    .ok_or(CommonError::EntryNotFound("organization".to_string()))?;
  updated_organization.founding_keys = claimed.founding_keys;
  updated_organization.founding_quorum = claimed.founding_quorum;
  updated_organization.grant = if creator == agent_info()?.agent_initial_pubkey
    && still_the_creators_proposal(&original.0)?
  {
    None
  } else {
    Some(require_coordinate(&original.0)?)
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

/// Who may delete an organisation, and nobody else:
///
/// - a coordinator of it, on their own grant. One is enough: an organisation may
///   run with a single coordinator, and the last one cannot leave, so this is their
///   way out;
/// - its creator, while it has no coordinator. Approval is what gives it its first,
///   and the last cannot be removed, so that means a proposal never approved:
///   withdrawing it is its author's act and needs no grant.
///
/// A network role does not cover it (`Ability::Dissolve`).
fn require_dissolve(organization: &ActionHash) -> ExternResult<()> {
  if can_i(Ability::Dissolve, Some(organization.clone()))?.is_some() {
    return Ok(());
  }
  let creator = get(organization.clone(), GetOptions::default())?
    .ok_or(CommonError::EntryNotFound("organization".to_string()))?
    .action()
    .author()
    .clone();
  if creator == agent_info()?.agent_initial_pubkey && still_the_creators_proposal(organization)? {
    return Ok(());
  }
  Err(OrganizationsError::NotCoordinator.into())
}

/// Whether an organisation is still its creator's proposal, which they edit or withdraw
/// with no grant. Without lists, until it has a coordinator: approval gives it its first.
/// With lists (spike for #616), approval writes no coordinator link, so until it is
/// accepted; from then on its creator acts through a seat on its lists, like anyone else,
/// and a creator no list names, or one a list has dropped, no longer edits or dissolves it.
fn still_the_creators_proposal(organization: &ActionHash) -> ExternResult<bool> {
  if has_lists(organization)? {
    return Ok(!is_organization_accepted(organization)?);
  }
  Ok(get_organization_coordinators_links(organization.clone())?.is_empty())
}

#[hdk_extern]
pub fn delete_organization(
  organization_original_action_hash: ActionHash,
) -> ExternResult<ActionHash> {
  require_dissolve(&organization_original_action_hash)?;

  // Delete member links first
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

    // Delete OrganizationMembers link
    delete_link(link.create_link_hash, GetOptions::default())?;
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

  // Delete coordinator links, and withdraw each coordinator's grant for this
  // organisation with them. The caller's own agents go last: each revocation
  // rests on the caller's grant, which must still be live when it is written.
  let coordinator_links =
    get_organization_coordinators_links(organization_original_action_hash.clone())?;
  let me = agent_info()?.agent_initial_pubkey;
  let mut holders = Vec::new();
  for link in coordinator_links {
    if let Some(user) = link.target.clone().into_action_hash() {
      holders.extend(get_user_agents(user)?);
    }
    delete_link(link.create_link_hash, GetOptions::default())?;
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

  // Delete contact links
  let contact_links =
    get_organization_contacts_links(organization_original_action_hash.clone())?;
  for link in contact_links {
    delete_link(link.create_link_hash, GetOptions::default())?;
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

/// Whether an organisation seats its coordinators by its own lists (spike for #616): its
/// claim carries founding keys, on a founded network.
fn has_lists(organization: &ActionHash) -> ExternResult<bool> {
  Ok(matches!(
    utils::grants::founding_for(&Some(organization.clone()))?,
    Ok(Some(_))
  ))
}
