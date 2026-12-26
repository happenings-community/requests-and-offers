use hdk::prelude::*;
use users_organizations_integrity::*;
use utils::errors::{CommonError, UsersError};
use utils::{
  check_if_progenitor, external_local_call, find_original_action_hash, resolve_chain_root,
  DnaProperties, EntityActionHashAgents, OriginalActionHash, PreviousActionHash,
};

use crate::external_calls::create_status;

#[hdk_extern]
pub fn create_user(input: User) -> ExternResult<Record> {
  let record = get_agent_user(agent_info()?.agent_initial_pubkey)?;
  if !record.is_empty() {
    return Err(UsersError::UserAlreadyExists.into());
  }

  let user_hash = create_entry(&EntryTypes::User(input.clone()))?;

  let record = get(user_hash.clone(), GetOptions::default())?
    .ok_or(CommonError::EntryNotFound("user".to_string()))?;

  let path = Path::from("users");
  create_link(
    path.path_entry_hash()?.clone(),
    user_hash.clone(),
    LinkTypes::AllUsers,
    (),
  )?;

  create_link(
    agent_info()?.agent_initial_pubkey,
    user_hash.clone(),
    LinkTypes::MyUser,
    (),
  )?;

  create_link(
    user_hash.clone(),
    agent_info()?.agent_initial_pubkey,
    LinkTypes::UserAgents,
    (),
  )?;

  // Create initial status (defaults to "pending")
  let created_status_record = create_status(user_hash.clone())?;

  create_link(
    user_hash.clone(),
    created_status_record.action_address().clone(),
    LinkTypes::UserStatus,
    (),
  )?;

  // Auto-registration as network administrator happens for the progenitor only, on a
  // network whose DNA properties name a progenitor key. On a network with no key nobody
  // becomes administrator by creating a profile: the first administrator is a deliberate
  // act, `claim_first_administrator`. Before #600 the first user of a keyless network was
  // registered here, and "first" was a read of the DHT, not a lock: a joiner whose node had
  // not yet received the existing administrator's grant (a first start with the relay
  // timing out, on the 22 November rehearsal) saw none and took the seat.
  if check_if_progenitor()? {
    register_as_network_administrator(user_hash.clone())?;
  }

  Ok(record)
}

fn register_as_network_administrator(user_hash: ActionHash) -> ExternResult<bool> {
  external_local_call(
    "add_administrator",
    "administration",
    EntityActionHashAgents {
      entity: "network".to_string(),
      entity_original_action_hash: OriginalActionHash(user_hash),
      agent_pubkeys: vec![agent_info()?.agent_initial_pubkey],
    },
  )
}

/// Whether the caller could become this network's first administrator now: no progenitor
/// key is configured, and no agent holds a live administrator grant as far as the caller's
/// node can see. The profile form asks it to decide whether to offer the
/// first-administrator box. It reads the network, so a node that has not synced yet can
/// answer true on a network that has an administrator: that is why the box is a choice the
/// person makes, never a default.
#[hdk_extern]
pub fn can_claim_first_administrator(_: ()) -> ExternResult<bool> {
  if DnaProperties::get_progenitor_pubkey()?.is_some() {
    return Ok(false);
  }
  // Asked of the grants, as `add_administrator` asks: the roster is an index anyone can
  // tombstone, and if the two disagreed the claim would fail after the box was offered.
  let an_administrator_exists: bool =
    external_local_call("is_there_an_administrator", "administration", ())?;
  Ok(!an_administrator_exists)
}

/// Makes the caller the first administrator of a network with no progenitor key, on their
/// explicit request (the first-administrator box on the profile form). Refuses on a keyed
/// network, where the progenitor alone holds the root, when an administrator is already
/// visible, and when the caller has no profile yet. It closes the accident of #600, a
/// joiner made administrator by a profile; it does not close a modified client writing
/// itself a root grant on a keyless network, which only a progenitor key does.
#[hdk_extern]
pub fn claim_first_administrator(_: ()) -> ExternResult<bool> {
  if DnaProperties::get_progenitor_pubkey()?.is_some() {
    return Err(UsersError::ProgenitorKeyConfigured.into());
  }
  let user_links = get_agent_user(agent_info()?.agent_initial_pubkey)?;
  let user_hash = user_links
    .first()
    .and_then(|link| link.target.clone().into_action_hash())
    .ok_or(UsersError::UserProfileRequired)?;
  let an_administrator_exists: bool =
    external_local_call("is_there_an_administrator", "administration", ())?;
  if an_administrator_exists {
    return Err(UsersError::AdministratorAlreadyExists.into());
  }
  register_as_network_administrator(user_hash)
}

#[hdk_extern]
pub fn get_latest_user_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>> {
  // A client may hold a revision: the update links hang off the chain root, and from a
  // revision none are found, so the revision came back as if it were the latest (#229).
  let original_action_hash = resolve_chain_root(original_action_hash);
  let link_type_filter = LinkTypes::UserUpdates
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  let links = get_links(
    LinkQuery::new(original_action_hash.clone(), link_type_filter),
    GetStrategy::Network,
  )?;
  let latest_link = links
    .into_iter()
    .max_by(|link_a, link_b| link_a.timestamp.cmp(&link_b.timestamp));
  let latest_user_hash = match latest_link {
    Some(link) => link
      .target
      .clone()
      .into_action_hash()
      .ok_or(CommonError::ActionHashNotFound("user".to_string()))?,
    None => original_action_hash.clone(),
  };
  get(latest_user_hash, GetOptions::default())
}

#[hdk_extern]
pub fn get_latest_user(original_action_hash: ActionHash) -> ExternResult<User> {
  let record = get_latest_user_record(original_action_hash.clone())?
    .ok_or(CommonError::EntryNotFound("user".to_string()))?;

  record
    .entry()
    .to_app_option()
    .map_err(CommonError::Serialize)?
    .ok_or(CommonError::EntryNotFound("user".to_string()).into())
}

#[hdk_extern]
pub fn get_agent_user(author: AgentPubKey) -> ExternResult<Vec<Link>> {
  {
    let link_type_filter = LinkTypes::MyUser
      .try_into_filter()
      .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
    get_links(
      LinkQuery::new(author, link_type_filter),
      GetStrategy::Network,
    )
  }
}

#[hdk_extern]
pub fn get_user_agents(user_original_action_hash: ActionHash) -> ExternResult<Vec<AgentPubKey>> {
  let link_type_filter = LinkTypes::UserAgents
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(user_original_action_hash, link_type_filter),
    GetStrategy::Network,
  )?;

  let agent_pubkeys: Vec<AgentPubKey> = links
    .iter()
    .filter_map(|link| link.target.clone().into_agent_pub_key())
    .collect();

  Ok(agent_pubkeys)
}

/// The most members one `get_warrant_status` call reads. Each member can mean one network
/// lookup per agent, so a screen with more members asks in parts.
pub const MAX_WARRANT_STATUS_USERS: usize = 50;

/// One member's warrant status, as `get_warrant_status` returns it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MemberWarrantStatus {
  pub user: ActionHash,
  pub status: contact_guard::WarrantStatus,
}

/// Whether each member is warranted, for the interface (#486): read on launch and on screen
/// load, so a warranted member's messages carry a warning and their listings are hidden,
/// and an unconfirmed status shows "Unconfirmed Status" with Check Again. Each member is
/// read from all of their agents, this device's store first, then the network. Writes do
/// not rely on this: `deliver` and the other contact points check again themselves.
#[hdk_extern]
pub fn get_warrant_status(users: Vec<ActionHash>) -> ExternResult<Vec<MemberWarrantStatus>> {
  if users.len() > MAX_WARRANT_STATUS_USERS {
    return Err(wasm_error!(WasmErrorInner::Guest(format!(
      "Ask about at most {MAX_WARRANT_STATUS_USERS} members at a time"
    ))));
  }
  users
    .into_iter()
    .map(|user| {
      // A member whose agents cannot be read is unchecked, not an error for the screen.
      let status = match get_user_agents(user.clone()) {
        Ok(agents) => contact_guard::member_warrant_status(&agents),
        Err(_) => contact_guard::WarrantStatus::Unchecked,
      };
      Ok(MemberWarrantStatus { user, status })
    })
    .collect()
}

#[derive(Serialize, Deserialize, Debug)]
pub struct UpdateUserInput {
  pub original_action_hash: OriginalActionHash,
  pub previous_action_hash: PreviousActionHash,
  pub updated_user: User,
}

#[hdk_extern]
pub fn update_user(input: UpdateUserInput) -> ExternResult<Record> {
  // The client's original may be a revision; the update link must anchor at
  // the Create or the next read from it will not find this edit.
  let original = find_original_action_hash(input.original_action_hash.0.clone())?;
  let original_record = must_get_valid_record(original.0.clone())?;

  let author = original_record.action().author().clone();
  if author != agent_info()?.agent_initial_pubkey {
    return Err(UsersError::NotAuthor.into());
  }

  let updated_user_hash = update_entry(input.previous_action_hash.into(), &input.updated_user)?;

  create_link(
    original,
    updated_user_hash.clone(),
    LinkTypes::UserUpdates,
    (),
  )?;

  // Users don't have service type links - this was removed
  // update_service_type_links would be called here if needed for other entities

  let record = get(updated_user_hash.clone(), GetOptions::default())?
    .ok_or(CommonError::EntryNotFound("user".to_string()))?;

  Ok(record)
}
