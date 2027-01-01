pub mod decimal;
pub mod dna_properties;
pub mod errors;
pub mod grants;
pub mod links;
pub mod listing_authority;
pub mod listing_rules;
pub mod listings;
pub mod types;
pub mod weeks;
/// Host-only helpers for calling an integrity zome's `validate` with one op.
#[cfg(not(target_arch = "wasm32"))]
pub mod validation_harness;

pub use decimal::Quantity;
pub use dna_properties::DnaProperties;
use errors::CommonError;
pub use types::*;

use std::io::Cursor;

use hdk::prelude::*;
use image::io::Reader as ImageReader;
use serde::{de::DeserializeOwned, Serialize};
use std::fmt::Debug;

pub fn check_if_progenitor() -> ExternResult<bool> {
  match DnaProperties::get_progenitor_pubkey()? {
    Some(progenitor_pubkey) => Ok(progenitor_pubkey == agent_info()?.agent_initial_pubkey),
    None => Ok(false),
  }
}

pub fn get_original_record(
  original_action_hash: OriginalActionHash,
) -> ExternResult<Option<Record>> {
  let Some(details) = get_details(original_action_hash.0, GetOptions::default())? else {
    return Ok(None);
  };

  match details {
    Details::Record(details) => Ok(Some(details.record)),
    _ => Err(CommonError::NotRecord.into()),
  }
}

/// Helper function to find the original action hash by traversing update chains
/// This ensures we always use the original entity action hash for operations that depend on it
///
/// Takes any action hash in an update chain and returns the original creation action hash
pub fn find_original_action_hash(action_hash: ActionHash) -> ExternResult<OriginalActionHash> {
  let mut current_hash = action_hash.clone();

  // Traverse backwards through the update chain. Only the actions are needed, and
  // `must_get_action` returns an action whether or not it has been tombstoned,
  // where `get` returns nothing for a tombstoned record. With `get`, a walk from a
  // later revision of a deleted listing stopped short of its Create, so callers
  // fell back to the revision, which carries no tombstone (#234).
  loop {
    let action = must_get_action(current_hash.clone())?;

    match action.hashed.content.data {
      ActionData::Create(_) => {
        // This is the original creation action
        return Ok(OriginalActionHash(current_hash));
      }
      ActionData::Update(update_action) => {
        // This is an update, continue traversing backwards
        current_hash = update_action.original_action_address;
      }
      _ => {
        // Unexpected action type
        return Err(CommonError::InvalidData("Unexpected action type".to_string()).into());
      }
    }
  }
}

/// Normalizes any action hash in an update chain to the chain's root (the `Create`).
///
/// This is the boundary rule for every zome entry point that accepts an "original"
/// action hash from a client: clients routinely hold a mid-chain `Update` hash,
/// because list surfaces read the LATEST record of an entity and a record's only
/// identity is its own action hash. Links, status paths, and revision histories are
/// all anchored at the root, so a mid-chain hash silently scatters them.
///
/// Unlike [`find_original_action_hash`] this never fails: an unresolvable chain
/// (record not yet gossiped, unexpected action type) falls back to the hash as
/// given, which is exactly the pre-normalization behavior.
pub fn resolve_chain_root(action_hash: ActionHash) -> ActionHash {
  match find_original_action_hash(action_hash.clone()) {
    Ok(root) => root.0,
    Err(_) => action_hash,
  }
}

/// The update links an entry's root holds: one per edit, each naming a revision.
///
/// Every `update_*` links from the chain root, so `root` must be the root (see
/// [`resolve_chain_root`]). Read these before anything is removed: once the root is
/// deleted, nothing else names the revisions.
pub fn get_update_links(
  root: ActionHash,
  update_links: impl LinkTypeFilterExt,
) -> ExternResult<Vec<Link>> {
  let link_type_filter = update_links
    .try_into_filter()
    .map_err(|e| CommonError::LinkError(e.to_string()))?;
  get_links(LinkQuery::new(root, link_type_filter), GetStrategy::Network)
}

/// An entry's whole chain, root first, then each revision its update links name.
pub fn chain_hashes(root: &ActionHash, update_links: &[Link]) -> Vec<ActionHash> {
  let mut hashes = vec![root.clone()];
  hashes.extend(
    update_links
      .iter()
      .filter_map(|link| link.target.clone().into_action_hash()),
  );
  hashes
}

/// Deletes an entry's whole chain: each revision, then the root. Deleting the root
/// alone leaves every revision readable by its own hash, and a client holding one (a
/// list shows the latest) would go on reading the entry. `hashes` is root first, as
/// [`chain_hashes`] gives it. Returns the root's delete.
pub fn delete_chain(hashes: &[ActionHash]) -> ExternResult<ActionHash> {
  let (root, revisions) = hashes.split_first().ok_or(CommonError::InvalidData(
    "a chain to delete has no root".to_string(),
  ))?;
  for revision in revisions {
    delete_entry(revision.clone())?;
  }
  delete_entry(root.clone())
}

pub fn get_all_revisions_for_entry(
  original_action_hash: OriginalActionHash,
  link_types: impl LinkTypeFilterExt,
) -> ExternResult<Vec<Record>> {
  // Callers may hold a mid-chain Update hash (the latest revision they read back), so
  // resolve the chain's true root: the revision links are anchored at the original
  // creation action and would otherwise be invisible from here.
  let original_action_hash = OriginalActionHash(resolve_chain_root(original_action_hash.0));
  let Some(original_record) = get_original_record(original_action_hash.clone())? else {
    return Ok(vec![]);
  };

  let link_type_filter = link_types
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let links = get_links(
    LinkQuery::new(original_action_hash.0, link_type_filter),
    GetStrategy::Network,
  )?;

  // A revision may be linked more than once; fetch each once.
  let mut seen = std::collections::HashSet::new();
  let records: Vec<Option<Record>> = links
    .into_iter()
    .filter(|link| seen.insert(link.target.clone()))
    .map(|link| {
      get(
        link
          .target
          .into_action_hash()
          .ok_or(CommonError::ActionHashNotFound("record".to_string()))?,
        GetOptions::default(),
      )
    })
    .collect::<ExternResult<Vec<Option<Record>>>>()?;
  let mut records: Vec<Record> = records.into_iter().flatten().collect();
  records.insert(0, original_record);

  Ok(records)
}

pub fn external_local_call<I, T>(fn_name: &str, zome_name: &str, payload: I) -> ExternResult<T>
where
  I: Clone + Serialize + Debug,
  T: Debug + DeserializeOwned,
{
  let zome_call_response = call(
    CallTargetCell::Local,
    ZomeName(zome_name.to_owned().into()),
    FunctionName(fn_name.into()),
    None,
    payload.clone(),
  )?;

  match zome_call_response {
    ZomeCallResponse::Ok(response) => Ok(response.decode().map_err(CommonError::Serialize)?),
    _ => Err(
      CommonError::External(format!(
        "Error while calling the {} function of the {} zome",
        fn_name, zome_name
      ))
      .into(),
    ),
  }
}

pub fn is_image(bytes: SerializedBytes) -> bool {
  let data = bytes.bytes().to_vec();
  let reader = match ImageReader::new(Cursor::new(data)).with_guessed_format() {
    Ok(reader) => reader,
    Err(_) => return false,
  };

  reader.decode().is_ok()
}

pub fn delete_links(
  base_address: impl Into<AnyLinkableHash>,
  link_type: impl LinkTypeFilterExt,
) -> ExternResult<bool> {
  let link_type_filter = link_type
    .try_into_filter()
    .map_err(|e| wasm_error!(WasmErrorInner::Guest(e.to_string())))?;
  let organization_updates_links = get_links(
    LinkQuery::new(base_address, link_type_filter),
    GetStrategy::Local,
  )?;

  for link in organization_updates_links {
    delete_link(link.create_link_hash, GetOptions::default())?;
  }

  Ok(true)
}
