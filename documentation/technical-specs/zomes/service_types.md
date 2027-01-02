# Service Types Zome (`service_types_integrity`, `service_types_coordinator`)

## 1. Overview

- **Purpose**: Manages `ServiceType` entries, the kinds of service a request or an offer names.
- **Classification**: a service type is technical or non-technical, through its `technical` field. There are no tags.
- **Moderation**: a service type is `pending`, `approved` or `rejected`. An accepted member suggests one; an administrator creates, approves, rejects, edits and deletes. Only an approved one can be linked to a request or an offer.
- **Zome structure**: `service_types_integrity` holds the entry, the link types and validation; `service_types_coordinator` holds the externs below.

### hREA Mapping

In the hREA/ValueFlows ontology, a `ServiceType` maps to a **ResourceSpecification** (not an `EconomicResource`): it is the template an Intent inside a Proposal refers to.

## Coordinator externs

Every `#[hdk_extern]` in `zomes/coordinator/service_types/src/service_type.rs`, `zomes/coordinator/service_types/src/lib.rs`, with its signature.

```rust
pub fn create_service_type(input: ServiceTypeInput) -> ExternResult<Record>
pub fn suggest_service_type(input: ServiceTypeInput) -> ExternResult<Record>
pub fn get_service_type(service_type_hash: ActionHash) -> ExternResult<Option<Record>>
pub fn get_latest_service_type_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>>
pub fn update_service_type(input: UpdateServiceTypeInput) -> ExternResult<ActionHash>
pub fn delete_service_type(service_type_hash: ActionHash) -> ExternResult<ActionHash>
pub fn get_pending_service_types(_: ()) -> ExternResult<Vec<Record>>
pub fn get_approved_service_types(_: ()) -> ExternResult<Vec<Record>>
pub fn get_rejected_service_types(_: ()) -> ExternResult<Vec<Record>>
pub fn approve_service_type(service_type_hash: ActionHash) -> ExternResult<()>
pub fn reject_service_type(service_type_hash: ActionHash) -> ExternResult<()>
pub fn reject_approved_service_type(service_type_hash: ActionHash) -> ExternResult<()>
pub fn is_service_type_approved(service_type_hash: ActionHash) -> ExternResult<bool>
pub fn get_service_type_status(service_type_hash: ActionHash) -> ExternResult<String>
pub fn get_requests_for_service_type(service_type_hash: ActionHash) -> ExternResult<Vec<Record>>
pub fn get_offers_for_service_type(service_type_hash: ActionHash) -> ExternResult<Vec<Record>>
pub fn get_users_for_service_type(service_type_hash: ActionHash) -> ExternResult<Vec<Record>>
pub fn get_service_type_for_entity(input: GetServiceTypeForEntityInput) -> ExternResult<Option<ActionHash>>
pub fn link_to_service_type(input: ServiceTypeLinkInput) -> ExternResult<()>
pub fn unlink_from_service_type(input: ServiceTypeLinkInput) -> ExternResult<()>
pub fn update_service_type_links(input: UpdateServiceTypeLinksInput) -> ExternResult<()>
pub fn get_service_types_for_entity(input: GetServiceTypeForEntityInput) -> ExternResult<Vec<ActionHash>>
pub fn delete_all_service_type_links_for_entity(input: GetServiceTypeForEntityInput) -> ExternResult<()>
```

Callbacks the conductor runs:

```rust
pub fn init(_: ()) -> ExternResult<InitCallbackResult>
#[hdk_extern(infallible)]
pub fn post_commit(committed_actions: Vec<SignedActionHashed>)
```

## 2. Integrity Zome (`service_types_integrity`)

### 2.1. Entry Types

```rust
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct ServiceType {
  pub name: String,
  pub description: String,
  pub technical: bool, // true for technical services, false for non-technical
  /// The grant this write rests on: an admin grant held by the
  /// author, or for a suggestion, a member grant.
  #[serde(default)]
  pub grant: Option<ActionHash>,
}
```

### 2.2. Validation Rules

- `name` must not be empty, and `description` must not be empty. No maximum length is checked.
- **Grant** (#378): a create needs an admin grant, or else a member grant; an update needs an admin grant. The rule runs on the entry op, the record op and the op an update's original receives. The coordinator sets the field; it is never taken from the client.
- **Deletes**: a delete carries no entry, so no grant. `delete_service_type` checks for an administrator in the coordinator; validation does not check a tombstone (see `documentation/architecture/validation.md`).
- **Links**: the zome has no validation rule for its links.

### 2.3. Link Types

```rust
pub enum LinkTypes {
  ServiceTypeUpdates,   // root service type -> a revision
  AllServiceTypes,      // "service_types" path and the three status paths -> service type
  ServiceTypeToRequest,
  RequestToServiceType,
  ServiceTypeToOffer,
  OfferToServiceType,
  ServiceTypeToUser,
  UserToServiceType,
}
```

## 3. Coordinator Zome (`service_types_coordinator`)

### 3.1. Path Anchors

- `service_types`: every service type that was created or suggested and not deleted.
- `service_types.status.pending`, `service_types.status.approved`, `service_types.status.rejected`: the status of a service type is which of these paths links it.

All four use the `AllServiceTypes` link type.

### 3.2. Inputs

```rust
pub struct ServiceTypeInput {
  pub service_type: ServiceType,
}

pub struct UpdateServiceTypeInput {
  pub original_action_hash: OriginalActionHash,
  pub previous_action_hash: PreviousActionHash,
  pub updated_service_type: ServiceType,
}

pub struct ServiceTypeLinkInput {
  pub service_type_hash: OriginalActionHash,
  pub action_hash: OriginalActionHash,
  pub entity: String, // "request", "offer" or "user"
}

pub struct UpdateServiceTypeLinksInput {
  pub action_hash: OriginalActionHash,
  pub entity: String,
  pub new_service_type_hashes: Vec<ActionHash>,
}

pub struct GetServiceTypeForEntityInput {
  pub original_action_hash: OriginalActionHash,
  pub entity: String,
}
```

### 3.3. Writing and moderation

| Function | Who | What it does |
|---|---|---|
| `suggest_service_type` | accepted member or administrator | creates the entry and links it as `pending` |
| `create_service_type` | administrator | creates the entry and links it as `approved` |
| `update_service_type` | administrator | writes a revision and a `ServiceTypeUpdates` link from the chain root; returns the revision's hash; the status does not change |
| `delete_service_type` | administrator | removes the `service_types` link and the status link, then deletes the root entry; it removes no link to a request, offer or user |
| `approve_service_type` | administrator | moves it to `approved`, from `pending` or `rejected`; refuses one already approved |
| `reject_service_type` | administrator | moves a `pending` one to `rejected`; refuses any other |
| `reject_approved_service_type` | administrator | moves an `approved` one to `rejected`, and unlinks it from the requests and offers that name it |

### 3.4. Reading

| Function | Returns |
|---|---|
| `get_service_type` | the record at the hash given, revision or not |
| `get_latest_service_type_record` | the latest revision; a revision's hash is resolved to the chain root first (#229) |
| `get_pending_service_types` | the latest revision of each pending one; administrator only |
| `get_approved_service_types` | the latest revision of each approved one |
| `get_rejected_service_types` | the latest revision of each rejected one; administrator only |
| `get_service_type_status` | `"pending"`, `"approved"` or `"rejected"`; a hash no status path links also reads as `"pending"` |
| `is_service_type_approved` | whether the `approved` path links it |

There is no extern that lists every status at once, or that filters by `technical`.

### 3.5. Links to requests, offers and users

| Function | What it does |
|---|---|
| `link_to_service_type` | writes both directions; for a request or an offer, refuses a service type that is not approved |
| `unlink_from_service_type` | deletes both directions |
| `update_service_type_links` | adds and removes links so the entity names exactly the hashes given |
| `delete_all_service_type_links_for_entity` | unlinks the entity from every service type it names |
| `get_service_types_for_entity` | every service type hash the entity names |
| `get_service_type_for_entity` | `None` for a request, offer or user hash: it follows the `ServiceTypeTo*` links, whose base is a service type, and nothing in the app calls it; use `get_service_types_for_entity` |
| `get_users_for_service_type` | the user records linked to a service type |
| `get_requests_for_service_type`, `get_offers_for_service_type` | the active listings that name the type, each once, as its latest revision |

The two listing reads hand the link targets to `get_listed_requests` or `get_listed_offers`, which keep a target only when it is its listing's latest revision and that revision is active.
An edit links its new revision and leaves the older links in place, so this keeps one entry per listing and drops a type an edit replaced.
Archived listings are left out.
These two reads and `get_users_for_service_type` expect the original hash of the service type: unlike the link writes, they do not resolve a revision's hash to the chain root.
Neither read is paged yet; the page input waits on the pagination note (#626) and the search model (#632).

## 4. Tests

- Sweettest: `tests/sweettest/tests/service_types.rs`.
