use hdk::prelude::*;
use utils::{
  external_local_call,
  grants::RevokeRolesOfInput,
  EntityActionHash, EntityAgent, OriginalActionHash, UpdateServiceTypeLinksInput,
};

/// Checks if a given agent is an administrator for a specified entity.
///
/// # Arguments
///
/// * [entity](cci:1://file:///home/soushi888/Projets/Holochain/requests-and-offers/dnas/requests_and_offers/zomes/coordinator/users_organizations/src/external_calls.rs:28:0-30:1) - A string slice that holds the name of the entity.
/// * `agent_pubkey` - The public key of the agent to check.
///
/// # Returns
///
/// * `ExternResult<bool>` - Returns `true` if the agent is an administrator, otherwise `false`.
pub fn check_if_agent_is_administrator(
  entity: &str,
  agent_pubkey: AgentPubKey,
) -> ExternResult<bool> {
  external_local_call(
    "check_if_agent_is_administrator",
    "administration",
    EntityAgent {
      entity: entity.to_string(),
      agent_pubkey,
    },
  )
}

/// Creates a status entry for a user based on their original action hash.
///
/// # Arguments
///
/// * `user_original_action_hash` - The action hash of the user for whom the status is being created.
///
/// # Returns
///
/// * `ExternResult<Record>` - Returns the newly created status record.
pub fn create_status(user_original_action_hash: ActionHash) -> ExternResult<Record> {
  external_local_call(
    "create_status",
    "administration",
    EntityActionHash {
      entity_original_action_hash: OriginalActionHash(user_original_action_hash),
      entity: "users".to_string(),
    },
  )
}

/// Retrieves all accepted entities of a specific type.
///
/// # Arguments
///
/// * [entity](cci:1://file:///home/soushi888/Projets/Holochain/requests-and-offers/dnas/requests_and_offers/zomes/coordinator/users_organizations/src/external_calls.rs:28:0-30:1) - A string representing the type of entities to retrieve.
///
/// # Returns
///
/// * `ExternResult<Vec<Link>>` - Returns a vector of links to the accepted entities.
pub fn get_accepted_entities(entity: String) -> ExternResult<Vec<Link>> {
  external_local_call("get_accepted_entities", "administration", entity)
}

/// Deletes the status of an entity based on its original action hash.
///
/// # Arguments
///
/// * `original_action_hash` - An `EntityActionHash` containing the original action hash and entity name.
///
/// # Returns
///
/// * `ExternResult<bool>` - Returns `true` if the status was successfully deleted, otherwise `false`.
pub fn delete_status(original_action_hash: EntityActionHash) -> ExternResult<bool> {
  external_local_call("delete_status", "administration", original_action_hash)
}

/// Checks if an entity is accepted based on its original action hash.
///
/// # Arguments
///
/// * `original_action_hash` - An `EntityActionHash` containing the original action hash and entity name.
///
/// # Returns
///
/// * `ExternResult<bool>` - Returns `true` if the entity is accepted, otherwise `false`.
pub fn check_if_entity_is_accepted(original_action_hash: EntityActionHash) -> ExternResult<bool> {
  external_local_call(
    "check_if_entity_is_accepted",
    "administration",
    original_action_hash,
  )
}

/// Updates service type links for an entity.
pub fn update_service_type_links(input: UpdateServiceTypeLinksInput) -> ExternResult<()> {
  external_local_call("update_service_type_links", "service_types", input)
}


/// Withdraws every live grant of one role an agent holds in a scope.
pub fn revoke_roles_of(input: RevokeRolesOfInput) -> ExternResult<usize> {
  external_local_call("revoke_roles_of", "administration", input)
}

/// What an invitation offers, and the calls that make and accept one, in
/// `administration`.
pub use utils::grants::Offer;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct InviteInput {
  pub invitee: ActionHash,
  pub offer: Offer,
}

/// Offers a role or a membership, on the caller's grant (ruling 46).
pub fn invite(input: InviteInput) -> ExternResult<ActionHash> {
  external_local_call("invite", "administration", input)
}

/// What `administration`'s `accept_invitation` passes to `accept_membership`
/// and `link_accepted_coordinator`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AcceptedInput {
  pub invitation: ActionHash,
  pub organization: ActionHash,
  pub device: ActionHash,
  pub grant: Option<ActionHash>,
}

/// The caller's User record and the `UserAgents` link that proves this device is
/// theirs.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MyDevice {
  pub user: ActionHash,
  pub device: ActionHash,
}

/// Input to `administration`'s `invitation_was_open`.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct InvitationOpenInput {
  pub invitation: ActionHash,
  pub at: Timestamp,
}
