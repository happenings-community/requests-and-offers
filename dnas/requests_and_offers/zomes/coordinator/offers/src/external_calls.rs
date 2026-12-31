use hdk::prelude::*;
use utils::{
  external_local_call, EntityActionHash,
  MediumOfExchangeLinkInput, ServiceTypeLinkInput,
  UpdateMediumOfExchangeLinksInput, UpdateServiceTypeLinksInput,
};

pub fn get_agent_user(agent_pubkey: AgentPubKey) -> ExternResult<Vec<Link>> {
  external_local_call("get_agent_user", "users_organizations", agent_pubkey)
}

/// The decision that approved a service type, if its current state is approved.
pub fn get_service_type_approval(service_type_hash: ActionHash) -> ExternResult<Option<ActionHash>> {
  external_local_call("get_service_type_approval", "service_types", service_type_hash)
}

pub fn link_to_service_type(input: ServiceTypeLinkInput) -> ExternResult<()> {
  external_local_call("link_to_service_type", "service_types", input)
}

pub fn update_service_type_links(input: UpdateServiceTypeLinksInput) -> ExternResult<()> {
  external_local_call("update_service_type_links", "service_types", input)
}

/// The decision that approved a medium of exchange, if its current state is approved.
pub fn get_medium_of_exchange_approval(medium_of_exchange_hash: ActionHash) -> ExternResult<Option<ActionHash>> {
  external_local_call(
    "get_medium_of_exchange_approval",
    "mediums_of_exchange",
    medium_of_exchange_hash,
  )
}

pub fn link_to_medium_of_exchange(input: MediumOfExchangeLinkInput) -> ExternResult<()> {
  external_local_call("link_to_medium_of_exchange", "mediums_of_exchange", input)
}

pub fn update_medium_of_exchange_links(
  input: UpdateMediumOfExchangeLinksInput,
) -> ExternResult<()> {
  external_local_call(
    "update_medium_of_exchange_links",
    "mediums_of_exchange",
    input,
  )
}

pub fn check_if_entity_is_accepted(original_action_hash: EntityActionHash) -> ExternResult<bool> {
  external_local_call(
    "check_if_entity_is_accepted",
    "administration",
    original_action_hash,
  )
}
