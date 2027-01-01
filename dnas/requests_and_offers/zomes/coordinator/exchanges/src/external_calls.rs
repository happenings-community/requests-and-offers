use hdk::prelude::*;
use utils::{external_local_call, EntityActionHash, OriginalActionHash};

/// The user record links for an agent. Used for the caller's own user and
/// for the other party's; both go through the extern, which reads the
/// network (see #237 for the self-lookup case).
pub fn get_agent_user(agent_pubkey: AgentPubKey) -> ExternResult<Vec<Link>> {
  external_local_call("get_agent_user", "users_organizations", agent_pubkey)
}

/// Whether an entity has accepted status.
pub fn check_if_entity_is_accepted(entity_type: String, entity_hash: ActionHash) -> ExternResult<bool> {
  let input = EntityActionHash {
    entity: entity_type,
    entity_original_action_hash: OriginalActionHash(entity_hash),
  };
  external_local_call("check_if_entity_is_accepted", "administration", input)
}

/// The latest revision of an offer, as its readers show it.
pub fn get_latest_offer_record(offer: ActionHash) -> ExternResult<Option<Record>> {
  external_local_call("get_latest_offer_record", "offers", offer)
}

/// The latest revision of a request, as its readers show it.
pub fn get_latest_request_record(request: ActionHash) -> ExternResult<Option<Record>> {
  external_local_call("get_latest_request_record", "requests", request)
}

/// The latest revision of a medium of exchange that counts.
pub fn get_latest_medium_of_exchange_record(medium: ActionHash) -> ExternResult<Option<Record>> {
  external_local_call("get_latest_medium_of_exchange_record", "mediums_of_exchange", medium)
}

/// Whether a service type is approved now: not pending, rejected or retired.
pub fn is_service_type_approved(service_type: ActionHash) -> ExternResult<bool> {
  external_local_call("is_service_type_approved", "service_types", service_type)
}

/// Whether a medium of exchange is approved now: not pending, rejected or retired.
pub fn is_medium_of_exchange_approved(medium: ActionHash) -> ExternResult<bool> {
  external_local_call("is_medium_of_exchange_approved", "mediums_of_exchange", medium)
}

/// A user's active offers, each at its latest revision.
pub fn get_user_active_offers(user: ActionHash) -> ExternResult<Vec<Record>> {
  external_local_call("get_user_active_offers", "offers", user)
}
