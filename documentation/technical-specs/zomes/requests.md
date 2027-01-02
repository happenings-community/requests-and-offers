# Requests Zome

## Overview

The Requests zome provides core functionality for creating, managing, and finding support requests in the Requests and Offers application. Requests represent needs expressed by users, projects, or organizations seeking assistance, skills, or resources from other members of the community.

## Technical Implementation

The Requests zome is implemented in two parts:

- **Integrity:** `dnas/requests_and_offers/zomes/integrity/requests`
- **Coordinator:** `dnas/requests_and_offers/zomes/coordinator/requests`

### Entry Types

#### Request

The `Request` entry represents a request for support or resources with the following structure:

```rust
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Request {
  /// The title of the request
  pub title: String,
  /// A detailed description of the request (max 1000 characters, supports markdown)
  pub description: String,
  /// How the requester prefers to be contacted (Email, Phone, Other)
  pub contact_preference: ContactPreference,
  /// When the request is needed: a preset or a window of dates (#380)
  pub timeframe: Option<Timeframe>,
  /// An estimate of the time the task takes, in hours: an exact decimal string,
  /// zero allowed. It describes the task and is never exchanged
  pub time_estimate_hours: Option<String>,
  /// What the request offers in payment, if it names a figure: an exact decimal
  /// above zero, in a unit (a currency, or a time-bank medium)
  pub amount: Option<Quantity>,
  /// Preferred time of day for the work/interaction
  pub time_preference: TimePreference,
  /// The requester's time zone
  pub time_zone: Option<TimeZone>,
  /// Preferred method of exchange (Exchange, Arranged, PayItForward, Open)
  pub exchange_preference: ExchangePreference,
  /// Type of interaction preferred (Virtual, InPerson)
  pub interaction_type: InteractionType,
  /// Additional links or resources related to the request
  pub links: Vec<String>,
}
```

Beside these, the entry carries the fields validation reads (`service_type_hash`, `service_type_approval`, `medium_of_exchange_hashes` and their approvals, and `grant`, described under Validation Rules) and, since stewarding step 3 (#234):

```rust
  /// The organisation the request is posted for: its original Organization record.
  /// Set when it is posted, never changed afterwards.
  pub organization: Option<ActionHash>,
  /// The poster's PostForOrganisation grant for that organisation.
  pub organization_grant: Option<ActionHash>,
  /// Active, Archived or Removed. `Removed` was `Deleted`; an old entry still reads.
  pub status: ListingStatus,
  /// Why it was removed or restored, at most 500 bytes. Who did it is the
  /// revision's author.
  pub status_reason: Option<String>,
```

Where the supporting types are defined as:

```rust
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum ContactPreference {
  Email,
  Phone,
  Other
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum TimePreference {
  Morning,
  Afternoon,
  Evening,
  NoPreference,
  Other
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum ExchangePreference {
  Exchange,
  Arranged,
  PayItForward,
  Open
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum InteractionType {
  Virtual,
  InPerson
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum TimeframePreset {
  WithinAFewDays,
  WithinTwoWeeks,
  WithinAMonth,
  Flexible,
}

/// A preset (a turnaround counted from agreeing), or a window of calendar
/// dates whose `end` is its due date. `start` and `end` are instants, not days.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Timeframe {
  Preset(TimeframePreset),
  Dates { start: Option<Timestamp>, end: Timestamp },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
/// The exchange quantity (`utils::decimal`): `value` is an exact decimal string
pub struct Quantity {
  pub value: String,
  pub unit: String,
}

// TimeZone is implemented as a String
pub type TimeZone = String;
```

### Link Types

The following link types are used to create relationships between requests and other entries:

- **RequestUpdates**: Links from the original request action to update actions (tracking chain).
- **AllRequests**: Legacy link type (still present for backward compatibility).
- **ActiveRequests**: Links from the bucket of the week the request was created in, `requests.active.w{n}` with `n` its create action's timestamp in microseconds divided by 604 800 000 000, to its original record (#626). Validation checks the week from the target's create action ("linked from the bucket of the week it was created in"). The target is the request's original record, never a revision (validation: "must be an original record, not a revision"), since readers take the latest revision from the original.
- **ArchivedRequests**: Links from "requests.archived" path to archived request entries only.
- **UserRequests**: Links from a user's `User` record to the requests created by that user. The target is the request's original record, never a revision.
- **OrganizationRequests**: Links from an organization's original record to requests posted for it. The target is the request's original record, never a revision.
- **RequestCreator**: Links from a request's original record to its creator's `User` record. Never tombstoned.
- **RequestOrganization**: Links from a request's ActionHash to its associated organization's ActionHash (if any).
- **RequestToServiceType**: Links from a request's ActionHash to an approved `ServiceType` ActionHash. This defines the type of service being requested.
  - Base: `Request` ActionHash
  - Target: `ServiceType` ActionHash (must be an approved `ServiceType`)
  - Link Tag: e.g., `"defines_service_type"` or the `ServiceType` ActionHash itself.

#### Active/Archived Path Pattern

The application uses separate DHT paths for active and archived requests to optimize query performance:

- **ActiveRequests**: `requests.active.w{n}` → Request (for visible/active requests), the bucket of its create's week
- **RequestWeeks**: `Path("requests.active.weeks")` → each bucket that exists, its week in the tag (eight little-endian bytes). Any member writes one, for the week the link is written in or the one before, with the week's bucket as target; never tombstoned (#626)
- **ArchivedRequests**: `Path("requests.archived")` → Request (for archived requests)

**Benefits**:
- Queries read only the active lists; readers still leave out an item whose latest revision is not active
- Performance remains optimal as archived requests accumulate
- Clear semantic separation of data states
- Reduced DHT load for common queries

**Archive Flow**:
1. A new request is linked from its week's bucket, `requests.active.w{n}`, with `ActiveRequests`, and the bucket is listed on `requests.active.weeks` if the author's node doesn't already see it there
2. When archived, a link is created in `requests.archived` with the `ArchivedRequests` link type; its link stays in its week's bucket, and readers leave the request out of the active list by its status
3. Entry status is also updated to `ListingStatus::Archived` for backward compatibility

## Core Functions

### Create Request

```rust
pub fn create_request(input: RequestInput) -> ExternResult<Record>
```

Creates a new request entry with the provided information.

During creation, the `requests_coordinator` zome must:

- Link the request to the one `ServiceType` named by `input.service_type_hash`, through the `service_types_coordinator` zome, which refuses a service type that is not approved.

**Parameters:**

- `input`: A `RequestInput` struct containing:
  - `request`: The request data
  - `organization`: Optional organisation the request is posted for. The poster needs a PostForOrganisation grant there (an organisation's coordinators, stewards and administrators hold one); the coordinator finds it and records it in `organization_grant`, and validation checks both. The organisation never changes afterwards.
  - `service_type_hash`: The one approved service type this request names. A listing names one service; several services in one exchange belong on the agreement, as separate commitments.

**Returns:**

- `Record`: The created request record
- `Error`: If creation fails

**Access Control:**

- Requires a valid user profile for the agent

### Get Latest Request Record

```rust
pub fn get_latest_request_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>>
```

Retrieves the latest record for a request, following any update links. A revision's hash is accepted too: the read resolves it to the chain root first, where the update links are. Asked with a revision, it used to return that revision as if it were the latest (#229).

**Parameters:**

- `original_action_hash`: The original action hash of the request, or any revision's

**Returns:**

- `Option<Record>`: The latest request record if found, None otherwise

### Get Latest Request

```rust
pub fn get_latest_request(original_action_hash: ActionHash) -> ExternResult<Request>
```

Retrieves the latest request entry data.

**Parameters:**

- `original_action_hash`: The original action hash of the request

**Returns:**

- `Request`: The latest request data
- `Error`: If request is not found or cannot be deserialized

### Update Request

```rust
pub fn update_request(input: UpdateRequestInput) -> ExternResult<Record>
```

Updates an existing request with new data.

During an update, the request's service type stays as it is: `input.service_type_hash` must equal the one the request already names, or the `requests_coordinator` zome refuses the update ("A request's service type cannot change; publish a new listing for a different one"). Validation holds it fixed too (#257).

**Parameters:**

- `input`: An `UpdateRequestInput` struct containing:
  - `original_action_hash`: The original action hash
  - `previous_action_hash`: The most recent action hash
  - `updated_request`: The updated request data
  - `service_type_hash`: The request's one service type, unchanged; a different hash is refused

**Returns:**

- `Record`: The updated request record
- `Error`: If update fails

**Access Control:**

- Its creator; an administrator; or, for an organisation's request, anyone holding ManageListings there (stewarding step 3), so the organisation's other coordinators carry on when its poster leaves. A removed request takes no change but a restore.

### Remove Request

```rust
pub fn remove_request(input: RequestStatusInput) -> ExternResult<Record>
```

Removes a request: a new revision that changes only its status, to `Removed`, and its `status_reason`. Nothing is erased (a delete on a chain only adds a tombstone, and every copy stays readable), so requests are removed, never deleted, and validation refuses a tombstone on a request or on its organisation link. A removed request leaves every public list, the service type and medium of exchange lists included, and stays readable by its creator in My Listings with the reason.

**An organisation that is out** (suspended, closed or rejected; stewarding step 4). Its listings leave every public list, the active and archived lists and the service type and medium lists included, and take no new interest or proposal; they come back when it is accepted again. So does a member's profile, seen by anyone but that member: in My Listings their own stay, so they can remove one. On the organisation's own page they show only to its coordinators, administrators and stewards, so those can find them to remove them. While it is out, the only change its coordinators or a listing's poster may make is removal: the app refuses a new listing, an edit, archiving and restoring (`ListingsPaused`), and on the read side a removal counts whether or not the organisation was accepted when it was written (a coordinator's on their ManageListings grant, so long as they were accepted), while any other change by them waits. Administrators and stewards act as usual, except that nobody posts a new listing for an organisation that is out. A listing posted while it was out, past the app, is never shown in a public list (its poster still sees it in My Listings), even after it is accepted again. A node that has not yet received an organisation's status treats it as not accepted until the status arrives.

**Parameters:**

- `input`: `{ original_action_hash, reason }`: the request, or any revision's hash, and an optional reason

**Returns:**

- `Record`: the removing revision

**Access Control:**

- Its creator, with or without a reason.
- Anyone else needs ModerateListings (administrators, and stewards where the stewarding module is on) or, for an organisation's request, ManageListings there, and a reason. The coordinator refuses a missing reason before writing; validation refuses it too.

### Restore Request

```rust
pub fn restore_request(input: RequestStatusInput) -> ExternResult<Record>
```

Restores a removed request to `Active`, with an optional reason, changing nothing else.

**Access Control:**

- Whoever could remove it, with a reason.
- Its creator restores only a removal they made themselves, from the key that made it. A removal by someone else is undone only by someone who could have made it: it was made for a reason, there is no re-approval, and the creator posts a new request instead. A removal made with ModerateListings, the network's moderation power, is undone only by someone holding it: the organisation's coordinators may restore their own coordinators' removals, not a moderator's.

There is no `delete_request`.

### Get Active Requests

```rust
pub fn get_active_requests(_: ()) -> ExternResult<Vec<Record>>
```

Retrieves all active requests, walking the weekly buckets listed on `requests.active.weeks`, and returns them oldest first, as before (#626).

**Parameters:**

- None (empty tuple)

**Returns:**

- `Vec<Record>`: Array of active request records only, the latest revision of each one, fetched in one batched read. An item whose latest revision cannot be resolved is left out and logged; the call fails only if the batched read itself fails

**Implementation Details:**
- Reads the index of weeks, skips weeks before the first one (`utils::weeks::FIRST_WEEK`, the week of 1 January 2027) and weeks starting more than an hour ahead of the node's clock, then reads each bucket with `LinkTypes::ActiveRequests`, leaving out links dated more than an hour ahead. Validation has no clock, so only the reader can leave out what a modified client dated ahead. Unpaged: paging is #637
- Uses `GetStrategy::Network` for DHT-wide queries
- Leaves out any item whose latest revision is not active, by its status: links stay in their bucket when an item is archived or removed

### Get Archived Requests

```rust
pub fn get_archived_requests(_: ()) -> ExternResult<Vec<Record>>
```

Retrieves all archived requests from the "requests.archived" path.

**Parameters:**

- None (empty tuple)

**Returns:**

- `Vec<Record>`: Array of archived request records only, the latest revision of each one, fetched in one batched read. An item whose latest revision cannot be resolved is left out and logged; the call fails only if the batched read itself fails

**Implementation Details:**
- Queries `Path("requests.archived")` with `LinkTypes::ArchivedRequests` filter
- Each link points at the archived revision, not the chain root, so each is resolved to its root before its latest revision is read. Read from the revision, a request removed or unarchived after archiving stayed in this list.
- Leaves out requests whose latest revision is `Removed`; the active, user and organisation lists do too.
- Uses `GetStrategy::Network` for DHT-wide queries

### Archive Request

```rust
pub fn archive_request(original_action_hash: ActionHash) -> ExternResult<bool>
```

Archives a request by moving it from the active path to the archived path.

**Parameters:**

- `original_action_hash`: The action hash of the request to archive

**Returns:**

- `bool`: true if successful
- `Error`: If archival fails

**Implementation Details:**
1. Gets the latest request record (follows update chain)
2. Checks permission (its creator, an administrator, or ManageListings for its organisation)
3. Updates entry status to `ListingStatus::Archived`
4. Leaves its link in its week's bucket: readers take the latest revision's status (#234)
5. Creates new link in "requests.archived" path
6. Creates update tracking link from original to new action

**Access Control:**

- Its creator; an administrator; or, for an organisation's request, anyone holding ManageListings there (stewarding step 3), so the organisation's other coordinators carry on when its poster leaves. A removed request takes no change but a restore.

### Get User Requests

```rust
pub fn get_user_requests(user_hash: ActionHash) -> ExternResult<Vec<Record>>
```

Retrieves all requests created by a specific user.

**Parameters:**

- `user_hash`: The action hash of the user profile

**Returns:**

- `Vec<Record>`: Array of request records created by the user, the latest revision of each one, fetched in one batched read. An item whose latest revision cannot be resolved is left out and logged; the call fails only if the batched read itself fails

### Get Organization Requests

```rust
pub fn get_organization_requests(organization_hash: ActionHash) -> ExternResult<Vec<Record>>
```

Retrieves all requests associated with a specific organization.

**Parameters:**

- `organization_hash`: The action hash of the organization

**Returns:**

- `Vec<Record>`: Array of request records associated with the organization
- `Error`: If retrieval fails

### Get User Active Requests

```rust
pub fn get_user_active_requests(user_hash: ActionHash) -> ExternResult<Vec<Record>>
```

Retrieves all active requests created by a specific user.

**Parameters:**

- `user_hash`: The action hash of the user profile

**Returns:**

- `Vec<Record>`: Array of active request records created by the user
- `Error`: If retrieval fails

**Implementation Details:**
- Calls `get_user_requests` and keeps only active status requests

### Get User Archived Requests

```rust
pub fn get_user_archived_requests(user_hash: ActionHash) -> ExternResult<Vec<Record>>
```

Retrieves all archived requests created by a specific user.

**Parameters:**

- `user_hash`: The action hash of the user profile

**Returns:**

- `Vec<Record>`: Array of archived request records created by the user
- `Error`: If retrieval fails

**Implementation Details:**
- Calls `get_user_requests` and keeps only archived status requests

### Get User Removed Requests

```rust
pub fn get_user_removed_requests(user_hash: ActionHash) -> ExternResult<Vec<Record>>
```

The removed requests a user created, the latest revision of each, for My Listings' Removed view.

### Get Request Creator

```rust
pub fn get_request_creator(request_hash: ActionHash) -> ExternResult<Option<ActionHash>>
```

Retrieves the creator of a request: the User record that posted it. A revision's hash is accepted and resolved to the chain root, where the creator link hangs. Asked with a revision it used to find nothing, and the interface took the revision's author instead, naming whoever last changed the request as its creator (#692).

**Parameters:**

- `request_hash`: The action hash of the request

**Returns:**

- `Option<ActionHash>`: The action hash of the creator user profile, if found
- `Error`: If retrieval fails

### Get Request Organization

```rust
pub fn get_request_organization(request_hash: ActionHash) -> ExternResult<Option<ActionHash>>
```

Retrieves the organization associated with a request, if any.

**Parameters:**

- `request_hash`: The action hash of the request

**Returns:**

- `Option<ActionHash>`: The action hash of the associated organization, if any
- `Error`: If retrieval fails

## Validation Rules

### Request Validation

- Title must be between 3 and 50 characters.
- Description must be between 10 and 1000 characters. Supports markdown formatting (rendered on frontend with `marked` + `DOMPurify`).
- Exactly one service type, `service_type_hash`, on the entry itself, which the coordinator fills in. Validation (`utils::listings`, #257) requires it on a create, requires it to name a `ServiceType` record, and holds it unchanged on every update. The links between a request and its service type must match it, in both directions (`service_types_integrity`). Beside it, `service_type_approval` names the `ServiceTypeStatus` entry that approved the type, which the coordinator fills in from the type's current decision. Validation requires it on a create, reads it with `must_get_valid_record`, and checks that it decides this very service type and that its decision is `Approved`; an update carries the same approval. The limit that remains: a type approved and later retired can still be named by its old approval, since that decision stays a valid record. Honest clients refuse a retired type at the coordinator.
- Links array must be present (can be empty).
- **Timeframe, estimate and amount** (#380). A timeframe is a preset or a window of dates. A preset is a turnaround counted from agreeing (its due date is set when the exchange is accepted, however old the listing); a window is calendar dates, and its `start` and `end` are instants, not days: a form that offers a date (part 2 of #370) stores the end of the chosen day in the author's time zone. A window must end after the action that writes it, within 365 days of it, and must not start after it ends. An update that leaves the timeframe as it was is not checked again, so a listing whose window has passed can still be edited; one that changes it is. `time_estimate_hours` is an exact decimal string, checked by `decimal_problem`, and zero is allowed: it is an estimate of the task, not a quantity, and is never exchanged. `amount`, when present, is a quantity: a decimal above zero (`AmountNotPositive`), with a unit (`AmountWithoutUnit`), which is the name of a medium of exchange, as on an agreement; a proposal carries it only when it is in the medium chosen. The rules are in `utils::listing_rules`; the window is checked before the grant, so a refusal names the field.
- **Grant** (#378). A request carries, in its `grant` field, the grant it rests on, held by its author. Posting one needs a member grant, which acceptance issues. Changing one needs its creator, who carries no grant (or their ModerateListings grant if they hold one, which the app carries only while its organisation is out; any other grant is refused, `CreatorGrantNotModeration`), an admin grant, or, for an organisation's listing, ManageListings there. The rule runs on the entry op, the record op and the op an update's original receives. The coordinator sets the field; it is never taken from the client. A request is never tombstoned: validation refuses a delete of one and of its own links; it is removed by status (below).

- **Organisation, removal and restore** (stewarding step 3, `utils::listing_authority`). A request posted for an organisation names its original Organization record and carries the poster's PostForOrganisation grant; an organisation grant with no organisation is refused, and the organisation is fixed from then on. An organisation link from it must join the organisation it names. It cannot be posted `Removed`, and a status reason is at most 500 bytes. A revision moving it to or from `Removed` changes nothing else. Its creator removes it, with or without a reason; anyone else needs ModerateListings, or ManageListings for its organisation, and a reason. A removed request takes no change but a restore; its creator restores only their own removal, nobody else restores a removal its creator made, and a removal whose grant confers ModerateListings is restored only on ModerateListings. Any other change needs its creator, an admin grant, or ManageListings for its organisation. Deletes are refused.
- **A removal stands until a restore that counted follows it.** Validation sees only the revision an update replaces, not which revision is latest, so readers do not simply take the newest `RequestUpdates` link: a removal no counted update follows wins over any newer revision (a restore is the only update validation lets follow a removal; `utils::listing_authority::latest_revision`). A restore whose author did not count when they wrote it, such as one written past the app on a revoked moderation grant, does not answer the removal. Nor does one not yet readable on the reader's node: the listing reads removed until it arrives. So a creator cannot undo someone else's removal by linking an older revision of their own again, or by branching an edit from one. Each `RequestUpdates` link must point at an `Update` in the chain its base roots, written by that update's author (`check_update_link`). A listing its creator removed is restored only by its creator. A restore always returns it to Active, even one archived before it was removed.
- **Its links are never tombstoned.** The active and archived lists, the creator's user link and the `RequestCreator` link, like the organisation links, refuse every tombstone: the listing stays, removed or not, and so does whose it is. A catalogue list (a service type's or a medium's listings) leaves out a listing whose state cannot be read, with a warning, rather than failing the whole list.

## Client Integration

The UI integrates with the Requests zome through a layered architecture designed for clarity, testability, and robust asynchronous operations using Effect TS:

1.  **UI Components (`.svelte` files):** Users interact with Svelte components. These components subscribe to reactive state from a `RequestsStore` and trigger actions by calling methods on this store.
2.  **Requests Store (`requests.store.svelte.ts`):** This Svelte 5 store, built with runes (`$state`, `$derived`, `$effect`), manages the reactive state related to requests (e.g., lists of requests, loading states, errors). It orchestrates user actions by creating and running Effect pipelines. These pipelines typically involve:
    - Calling methods on the `RequestsService`.
    - Handling success and error outcomes.
    - Updating the store's reactive state.
    - Managing caching (`EntityCache`) and cross-store communication (`storeEventBus`).
      The store is instantiated as a singleton using a factory pattern, as detailed in `effect-patterns.md`.
3.  **Requests Service (`requests.service.ts`):** This service encapsulates all direct communication with the Holochain "requests" zome. It wraps zome calls within Effect computations, providing typed errors (`RequestError`) and abstracting the raw Holochain client interactions. It depends on the `HolochainClientServiceTag` for actual zome calls.
4.  **Holochain Zome (`requests_coordinator`):** The backend Rust zome executes the core business logic.

This pattern ensures a clean separation of concerns and leverages Effect TS for managing all side effects, asynchronous flows, and dependencies.

... (rest of the code remains the same)

### Requests Service

The `RequestsService` acts as a crucial bridge between the UI's state management layer (stores) and the Holochain backend. It encapsulates all direct calls to the "requests" zome functions. Key characteristics include:

- **Effect-based Operations:** All methods return `Effect` types, allowing for composable, lazy, and robust asynchronous operations. This aligns with the patterns in `effect-patterns.md`.
- **Typed Errors:** Zome call failures or business logic errors are mapped to a specific `RequestError` type, providing clear and typed error handling.
- **Abstraction of Holochain Client:** It hides the complexities of `AppWebsocket.callZome`, offering a cleaner API to the rest of the frontend.
- **Dependency Injection:** The service itself is typically provided as an Effect `Layer` and depends on the `HolochainClientServiceTag` (which provides the actual Holochain client instance) for its operations.

The service interface is defined as follows:

```typescript
export type RequestsService = {
  createRequest: (
    request: RequestInDHT,
    organizationHash?: ActionHash,
  ) => Effect<never, RequestError, Record>;
  getLatestRequestRecord: (
    originalActionHash: ActionHash,
  ) => Effect<never, RequestError, Record | null>;
  getLatestRequest: (
    originalActionHash: ActionHash,
  ) => Effect<never, RequestError, RequestInDHT | null>;
  updateRequest: (
    originalActionHash: ActionHash,
    previousActionHash: ActionHash,
    updatedRequest: RequestInDHT,
  ) => Effect<never, RequestError, Record>;
  // Active/Archived queries
  getActiveRequestsRecords: () => Effect<never, RequestError, Record[]>;
  getArchivedRequestsRecords: () => Effect<never, RequestError, Record[]>;
  getUserActiveRequestsRecords: (
    userHash: ActionHash,
  ) => Effect<never, RequestError, Record[]>;
  getUserArchivedRequestsRecords: (
    userHash: ActionHash,
  ) => Effect<never, RequestError, Record[]>;
  // User and organization queries
  getUserRequestsRecords: (
    userHash: ActionHash,
  ) => Effect<never, RequestError, Record[]>;
  getOrganizationRequestsRecords: (
    organizationHash: ActionHash,
  ) => Effect<never, RequestError, Record[]>;
  // Management operations
  removeRequest: (requestHash: ActionHash, reason?: string | null) => Effect<never, RequestError, Record>;
  restoreRequest: (requestHash: ActionHash, reason?: string | null) => Effect<never, RequestError, Record>;
  archiveRequest: (requestHash: ActionHash) => Effect<never, RequestError, boolean>;
};
```

### Requests Store

The `RequestsStore` is the primary interface for UI components to interact with request-related data and operations. It follows the Effect-driven Svelte store pattern detailed in `effect-patterns.md`:

- **Factory Pattern & Singleton Instantiation:** The store is created by a factory function that returns an Effect. This Effect, when run once with necessary dependencies (like `RequestsServiceTag`, `EntityCacheTag`, `StoreEventBusTag`), produces a singleton store instance.
- **Reactive State with Svelte 5 Runes:** Internal state (e.g., `requests: $state([])`, `loading: $state(false)`, `error: $state(null)`) is managed using Svelte 5 runes for fine-grained reactivity.
- **Effect-returning Methods:** Public methods (e.g., `createRequest`, `getAllRequests`) return `Effect` types. UI components call these methods and then run the returned Effect (e.g., using `E.runPromise(store.createRequest(...))`).
- **Orchestration:** The store methods orchestrate calls to the `RequestsService`, handle caching logic using `EntityCache`, manage loading/error states, and emit/listen to events via `storeEventBus` for cross-store synchronization.
- **`ServiceType` Handling:**
  - When creating or updating requests, the `RequestInDHT` object passed to store methods will include `service_type_action_hashes`. These hashes are typically sourced from UI components like a `ServiceTypeSelector` which might interact with a `ServiceTypesStore`.
  - For displaying requests, the store might fetch `ServiceType` details (names, descriptions) based on the stored `service_type_action_hashes`, potentially by coordinating with a `ServiceTypesStore` or by including resolved data in its `UIRequest` type.

The store interface is defined as:

```typescript
// Assuming UIRequest is a type that might include resolved ServiceType names for display
// and RequestInDHT is the TypeScript equivalent of the Rust Request struct.
// ServiceType would be imported from service_types zome's types.
import type { ActionHash, Record } from "@holochain/client";
import type { Effect } from "@effect/io/Effect";
import type {
  EntityCache,
  EntityCacheTag,
} from "$lib/utils/entityCache.effect"; // Example path
import type { StoreEventBusTag } from "$lib/utils/eventBus.effect"; // Example path
import type {
  RequestsServiceTag,
  RequestError,
} from "$lib/services/zomes/requests.service"; // Example path
import type { ServiceType } from "$lib/types/holochain/service_types"; // Example path
import type {
  RequestInDHT,
  ContactPreference,
  TimePreference,
  ExchangePreference,
  InteractionType,
} from "$lib/types/holochain/requests"; // Example path

export type RequestStoreError =
  | RequestError
  | /* other store-specific errors */ Error;

export type UIRequest = RequestInDHT & {
  original_action_hash: ActionHash; // Ensure original_action_hash is part of UIRequest
  resolvedServiceTypes?: ServiceType[];
  // Potentially other UI-specific fields like creator profile, organization details
};

export type RequestsStore = {
  // Reactive State (actual implementation uses $state internally, accessed via store.requests() etc.)
  readonly requests: UIRequest[];
  readonly activeRequests: UIRequest[];      // Active requests only
  readonly archivedRequests: UIRequest[];    // Archived requests only
  readonly loading: boolean;
  readonly error: string | null;
  readonly cache: EntityCache<UIRequest>;

  // Methods returning Effects
  getLatestRequest: (
    originalActionHash: ActionHash,
  ) => Effect<
    RequestsServiceTag | EntityCacheTag,
    RequestStoreError,
    UIRequest | null
  >;
  getActiveRequests: () => Effect<
    RequestsServiceTag | EntityCacheTag | StoreEventBusTag,
    RequestStoreError,
    UIRequest[]
  >;
  getArchivedRequests: () => Effect<
    RequestsServiceTag | EntityCacheTag | StoreEventBusTag,
    RequestStoreError,
    UIRequest[]
  >;
  getUserActiveRequests: (
    userHash: ActionHash,
  ) => Effect<
    RequestsServiceTag | EntityCacheTag,
    RequestStoreError,
    UIRequest[]
  >;
  getUserArchivedRequests: (
    userHash: ActionHash,
  ) => Effect<
    RequestsServiceTag | EntityCacheTag,
    RequestStoreError,
    UIRequest[]
  >;
  getOrganizationRequests: (
    organizationHash: ActionHash,
  ) => Effect<
    RequestsServiceTag | EntityCacheTag,
    RequestStoreError,
    UIRequest[]
  >;
  createRequest: (
    request: RequestInDHT,
    organizationHash?: ActionHash,
  ) => Effect<RequestsServiceTag | StoreEventBusTag, RequestStoreError, Record>;
  updateRequest: (
    originalActionHash: ActionHash,
    previousActionHash: ActionHash,
    updatedRequest: RequestInDHT,
  ) => Effect<RequestsServiceTag | StoreEventBusTag, RequestStoreError, Record>;
  archiveRequest: (
    requestHash: ActionHash,
  ) => Effect<RequestsServiceTag | StoreEventBusTag, RequestStoreError, Record>;
  removeRequest: (
    requestHash: ActionHash,
    reason?: string | null,
  ) => Effect<RequestsServiceTag | StoreEventBusTag, RequestStoreError, void>;
  restoreRequest: (
    requestHash: ActionHash,
    reason?: string | null,
  ) => Effect<RequestsServiceTag | StoreEventBusTag, RequestStoreError, void>;
  invalidateCache: () => Effect<never, never, void>; // Example: might be an Effect if it involves async ops
};
```

Key implementation aspects include:

- **Svelte 5 runes (`$state`, `$derived`, `$effect`)** for reactive state management.
- **`EntityCache`** for caching fetched data to reduce backend calls and manage data consistency.
- **`storeEventBus`** for cross-store communication (e.g., invalidating related caches in other stores upon creation/update/deletion of a request) and state synchronization.
- **`Effect`** for robust error handling, composable asynchronous operations, and managing dependencies via `Context.Tag` and `Layer`.

## hREA Integration

Requests are designed to integrate with the hREA economic model as follows:

- Requests are mapped to hREA `Intents`.
- The `ServiceType` entries linked to a Request (via `service_type_action_hashes`) are mapped to hREA `ResourceSpecifications`. These `ServiceTypes` define the skills or services being requested.
- Request process states align with hREA economic process states

## Usage Examples

### Creating a Request

```typescript
// Using the requests store
// Assume serviceTypeActionHash1, serviceTypeActionHash2 are ActionHashes of approved ServiceTypes
// obtained from a ServiceTypeSelector component or ServiceTypesStore.
// RequestInDHT should match the Rust struct definition, excluding fields auto-set by the zome (like creator, timestamp).
const newRequestData: RequestInDHT = {
  title: "Development assistance needed for UI components",
  description:
    "Looking for a Svelte expert to help build reusable UI components for our Holochain app, focusing on accessibility and performance. Experience with Effect TS is a plus.",
  service_type_action_hashes: [serviceTypeActionHash1, serviceTypeActionHash2],
  contact_preference: ContactPreference.Email, // Ensure ContactPreference enum/type is imported/available
  time_preference: TimePreference.NoPreference, // Ensure TimePreference enum/type is imported/available
  exchange_preference: ExchangePreference.Arranged, // Ensure ExchangePreference enum/type is imported/available
  interaction_type: InteractionType.Virtual, // Ensure InteractionType enum/type is imported/available
  // timeframe, time_estimate_hours, amount, time_zone, links are optional
  timeframe: { Preset: 'WithinTwoWeeks' }, // or { Dates: { start: null, end } }, in microseconds
  time_estimate_hours: '20.5', // an exact decimal string, never a number
  links: ["https://github.com/project-repo/issues/123"],
};

// For a personal request
const result = await pipe(
  requestsStore.createRequest(newRequest),
  E.runPromise,
);

// For an organization request
const result = await pipe(
  requestsStore.createRequest(newRequest, organizationHash),
  E.runPromise,
);
```

### Getting Active Requests

```typescript
// Using the requests store
const activeRequests = await pipe(requestsStore.getActiveRequests(), E.runPromise);
```

### Getting Archived Requests

```typescript
// Using the requests store
const archivedRequests = await pipe(requestsStore.getArchivedRequests(), E.runPromise);
```

### Getting User Requests (Active)

```typescript
// Get active requests for a specific user
const userActiveRequests = await pipe(
  requestsStore.getUserActiveRequests(userAgentPubKey),
  E.runPromise,
);
```

### Getting User Requests (Archived)

```typescript
// Get archived requests for a specific user
const userArchivedRequests = await pipe(
  requestsStore.getUserArchivedRequests(userAgentPubKey),
  E.runPromise,
);
```

### Archiving a Request

```typescript
// Archive a request (moves it from active to archived)
const result = await pipe(
  requestsStore.archiveRequest(requestHash),
  E.runPromise,
);
```

### Updating a Request

```typescript
// Using the requests store
const updatedRequest: RequestInDHT = {
  ...existingRequest,
  title: "Updated title",
  description: "Updated description",
};

const result = await pipe(
  requestsStore.updateRequest(
    existingRequest.original_action_hash,
    existingRequest.previous_action_hash,
    updatedRequest,
  ),
  E.runPromise,
);
```

### Removing a Request

```typescript
// Using the requests store: hidden from public lists, kept, restorable
await pipe(requestsStore.removeRequest(requestHash, 'Duplicate of another listing'), E.runPromise);
```
