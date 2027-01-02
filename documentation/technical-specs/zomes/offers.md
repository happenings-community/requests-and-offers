# Offers Zome

## Overview

The Offers zome provides core functionality for creating, managing, and finding support offers in the Requests and Offers application. Offers represent capabilities, skills, or resources that users, projects, or organizations can provide to other members of the community.

## Technical Implementation

The Offers zome is implemented in two parts:

- **Integrity:** `dnas/requests_and_offers/zomes/integrity/offers`
- **Coordinator:** `dnas/requests_and_offers/zomes/coordinator/offers`

### Entry Types

#### Offer

The `Offer` entry represents an offer of support or resources with the following structure:

```rust
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct Offer {
  /// The title of the offer
  pub title: String,
  /// A detailed description of the offer (max 1000 characters, supports markdown)
  pub description: String,
  /// Preferred time of day for the work/interaction
  pub time_preference: TimePreference,
  /// When the offer is offered: a preset or a window of dates (#380)
  pub timeframe: Option<Timeframe>,
  /// An estimate of the time the task takes, in hours: an exact decimal string,
  /// zero allowed. It describes the task and is never exchanged
  pub time_estimate_hours: Option<String>,
  /// What the offer asks in payment, if it names a figure: an exact decimal
  /// above zero, in a unit (a currency, or a time-bank medium)
  pub amount: Option<Quantity>,
  /// The offerer's time zone
  pub time_zone: Option<TimeZone>,
  /// Preferred method of exchange (Exchange, Arranged, PayItForward, Open)
  pub exchange_preference: ExchangePreference,
  /// Type of interaction offered (Virtual, InPerson)
  pub interaction_type: InteractionType,
  /// Additional links or resources related to the offer
  pub links: Vec<String>,
}
```

Beside these, the entry carries the fields validation reads (`service_type_hash`, `service_type_approval`, `medium_of_exchange_hashes` and their approvals, and `grant`, described under Validation Rules) and, since stewarding step 3 (#234):

```rust
  /// The organisation the offer is posted for: its original Organization record.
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
pub enum TimeframePreset {
  WithinAFewDays,
  WithinTwoWeeks,
  WithinAMonth,
  Flexible,
}

/// A preset (a turnaround counted from agreeing), or a window of calendar
/// dates whose `end` is its due date. `start` and `end` are instants, not days.
pub enum Timeframe {
  Preset(TimeframePreset),
  Dates { start: Option<Timestamp>, end: Timestamp },
}

/// The exchange quantity (`utils::decimal`): `value` is an exact decimal string
pub struct Quantity {
  pub value: String,
  pub unit: String,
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

// TimeZone is implemented as a String
pub type TimeZone = String;
```

### Link Types

The following link types are used to create relationships between offers and other entries:

- **OfferUpdates**: Links from the original offer action to update actions (tracking chain).
- **AllOffers**: Legacy link type (still present for backward compatibility).
- **ActiveOffers**: Links from the bucket of the week the offer was created in, `offers.active.w{n}` with `n` its create action's timestamp in microseconds divided by 604 800 000 000, to its original record (#626). Validation checks the week from the target's create action ("linked from the bucket of the week it was created in"). The target is the offer's original record, never a revision (validation: "must be an original record, not a revision"), since readers take the latest revision from the original.
- **ArchivedOffers**: Links from "offers.archived" path to archived offer entries only.
- **UserOffers**: Links from a user's `User` record to the offers created by that user. The target is the offer's original record, never a revision.
- **OrganizationOffers**: Links from an organization's original record to offers posted for it. The target is the offer's original record, never a revision.
- **OfferCreator**: Links from an offer's original record to its creator's `User` record. Never tombstoned.
- **OfferOrganization**: Links from an offer's ActionHash to its associated organization's ActionHash (if any).
- **OfferToServiceType**: Links from an offer's ActionHash to an approved `ServiceType` ActionHash. This defines the type of service being offered.
  - Base: `Offer` ActionHash
  - Target: `ServiceType` ActionHash (must be an approved `ServiceType`)
  - Link Tag: e.g., `"defines_service_type"` or the `ServiceType` ActionHash itself.

#### Active/Archived Path Pattern

The application uses separate DHT paths for active and archived offers to optimize query performance:

- **ActiveOffers**: `offers.active.w{n}` → Offer (for visible/active offers), the bucket of its create's week
- **OfferWeeks**: `Path("offers.active.weeks")` → each bucket that exists, its week in the tag (eight little-endian bytes). Any member writes one, for the week the link is written in or the one before, with the week's bucket as target; never tombstoned (#626)
- **ArchivedOffers**: `Path("offers.archived")` → Offer (for archived offers)

**Benefits**:
- Queries read only the active lists; readers still leave out an item whose latest revision is not active
- Performance remains optimal as archived offers accumulate
- Clear semantic separation of data states
- Reduced DHT load for common queries

**Archive Flow**:
1. A new offer is linked from its week's bucket, `offers.active.w{n}`, with `ActiveOffers`, and the bucket is listed on `offers.active.weeks` if the author's node doesn't already see it there
2. When archived, a link is created in `offers.archived` with the `ArchivedOffers` link type; its link stays in its week's bucket, and readers leave the offer out of the active list by its status
3. Entry status is also updated to `ListingStatus::Archived` for backward compatibility

## Core Functions

### Create Offer

```rust
pub fn create_offer(input: OfferInput) -> ExternResult<Record>
```

Creates a new offer entry with the provided information.

During creation, the `offers_coordinator` zome must:

- Link the offer to the one `ServiceType` named by `input.service_type_hash`, through the `service_types_coordinator` zome, which refuses a service type that is not approved.

**Parameters:**

- `input`: An `OfferInput` struct containing:
  - `offer`: The offer data
  - `organization`: Optional organisation the offer is posted for. The poster needs a PostForOrganisation grant there (an organisation's coordinators, stewards and administrators hold one); the coordinator finds it and records it in `organization_grant`, and validation checks both. The organisation never changes afterwards.
  - `service_type_hash`: The one approved service type this offer names. A listing names one service; several services in one exchange belong on the agreement, as separate commitments.

**Returns:**

- `Record`: The created offer record
- `Error`: If creation fails

**Access Control:**

- Requires a valid user profile for the agent

### Get Latest Offer Record

```rust
pub fn get_latest_offer_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>>
```

Retrieves the latest record for an offer, following any update links. A revision's hash is accepted too: the read resolves it to the chain root first, where the update links are. Asked with a revision, it used to return that revision as if it were the latest (#229).

**Parameters:**

- `original_action_hash`: The original action hash of the offer, or any revision's

**Returns:**

- `Option<Record>`: The latest offer record if found, None otherwise

### Get Latest Offer

```rust
pub fn get_latest_offer(original_action_hash: ActionHash) -> ExternResult<Offer>
```

Retrieves the latest offer entry data.

**Parameters:**

- `original_action_hash`: The original action hash of the offer

**Returns:**

- `Offer`: The latest offer data
- `Error`: If offer is not found or cannot be deserialized

### Update Offer

```rust
pub fn update_offer(input: UpdateOfferInput) -> ExternResult<Record>
```

Updates an existing offer with new data.

During an update, the offer's service type stays as it is: `input.service_type_hash` must equal the one the offer already names, or the `offers_coordinator` zome refuses the update ("A offer's service type cannot change; publish a new listing for a different one"). Validation holds it fixed too (#257).

**Parameters:**

- `input`: An `UpdateOfferInput` struct containing:
  - `original_action_hash`: The original action hash
  - `previous_action_hash`: The most recent action hash
  - `updated_offer`: The updated offer data
  - `service_type_hash`: The offer's one service type, unchanged; a different hash is refused

**Returns:**

- `Record`: The updated offer record
- `Error`: If update fails

**Access Control:**

- Its creator; an administrator; or, for an organisation's offer, anyone holding ManageListings there (stewarding step 3), so the organisation's other coordinators carry on when its poster leaves. A removed offer takes no change but a restore.

### Remove Offer

```rust
pub fn remove_offer(input: OfferStatusInput) -> ExternResult<Record>
```

Removes an offer: a new revision that changes only its status, to `Removed`, and its `status_reason`. Nothing is erased (a delete on a chain only adds a tombstone, and every copy stays readable), so offers are removed, never deleted, and validation refuses a tombstone on an offer or on its organisation link. A removed offer leaves every public list, the service type and medium of exchange lists included, and stays readable by its creator in My Listings with the reason.

**An organisation that is out** (suspended, closed or rejected; stewarding step 4). Its listings leave every public list, the active and archived lists and the service type and medium lists included, and take no new interest or proposal; they come back when it is accepted again. So does a member's profile, seen by anyone but that member: in My Listings their own stay, so they can remove one. On the organisation's own page they show only to its coordinators, administrators and stewards, so those can find them to remove them. While it is out, the only change its coordinators or a listing's poster may make is removal: the app refuses a new listing, an edit, archiving and restoring (`ListingsPaused`), and on the read side a removal counts whether or not the organisation was accepted when it was written (a coordinator's on their ManageListings grant, so long as they were accepted), while any other change by them waits. Administrators and stewards act as usual, except that nobody posts a new listing for an organisation that is out. A listing posted while it was out, past the app, is never shown in a public list (its poster still sees it in My Listings), even after it is accepted again. A node that has not yet received an organisation's status treats it as not accepted until the status arrives.

**Parameters:**

- `input`: `{ original_action_hash, reason }`: the offer, or any revision's hash, and an optional reason

**Returns:**

- `Record`: the removing revision

**Access Control:**

- Its creator, with or without a reason.
- Anyone else needs ModerateListings (administrators, and stewards where the stewarding module is on) or, for an organisation's offer, ManageListings there, and a reason. The coordinator refuses a missing reason before writing; validation refuses it too.

### Restore Offer

```rust
pub fn restore_offer(input: OfferStatusInput) -> ExternResult<Record>
```

Restores a removed offer to `Active`, with an optional reason, changing nothing else.

**Access Control:**

- Whoever could remove it, with a reason.
- Its creator restores only a removal they made themselves, from the key that made it. A removal by someone else is undone only by someone who could have made it: it was made for a reason, there is no re-approval, and the creator posts a new offer instead. A removal made with ModerateListings, the network's moderation power, is undone only by someone holding it: the organisation's coordinators may restore their own coordinators' removals, not a moderator's.

There is no `delete_offer`.

### Get Active Offers

```rust
pub fn get_active_offers(_: ()) -> ExternResult<Vec<Record>>
```

Retrieves all active offers, walking the weekly buckets listed on `offers.active.weeks`, and returns them oldest first, as before (#626).

**Parameters:**

- None (empty tuple)

**Returns:**

- `Vec<Record>`: Array of active offer records only, the latest revision of each one, fetched in one batched read. An item whose latest revision cannot be resolved is left out and logged; the call fails only if the batched read itself fails

**Implementation Details:**
- Reads the index of weeks, skips weeks before the first one (`utils::weeks::FIRST_WEEK`, the week of 1 January 2027) and weeks starting more than an hour ahead of the node's clock, then reads each bucket with `LinkTypes::ActiveOffers`, leaving out links dated more than an hour ahead. Validation has no clock, so only the reader can leave out what a modified client dated ahead. Unpaged: paging is #637
- Uses `GetStrategy::Network` for DHT-wide queries
- Leaves out any item whose latest revision is not active, by its status: links stay in their bucket when an item is archived or removed

### Get Archived Offers

```rust
pub fn get_archived_offers(_: ()) -> ExternResult<Vec<Record>>
```

Retrieves all archived offers from the "offers.archived" path.

**Parameters:**

- None (empty tuple)

**Returns:**

- `Vec<Record>`: Array of archived offer records only, the latest revision of each one, fetched in one batched read. An item whose latest revision cannot be resolved is left out and logged; the call fails only if the batched read itself fails

**Implementation Details:**
- Queries `Path("offers.archived")` with `LinkTypes::ArchivedOffers` filter
- Each link points at the archived revision, not the chain root, so each is resolved to its root before its latest revision is read. Read from the revision, an offer removed or unarchived after archiving stayed in this list.
- Leaves out offers whose latest revision is `Removed`; the active, user and organisation lists do too.
- Uses `GetStrategy::Network` for DHT-wide queries

### Archive Offer

```rust
pub fn archive_offer(original_action_hash: ActionHash) -> ExternResult<bool>
```

Archives an offer by moving it from the active path to the archived path.

**Parameters:**

- `original_action_hash`: The action hash of the offer to archive

**Returns:**

- `bool`: true if successful
- `Error`: If archival fails

**Implementation Details:**
1. Gets the latest offer record (follows update chain)
2. Checks permission (its creator, an administrator, or ManageListings for its organisation)
3. Updates entry status to `ListingStatus::Archived`
4. Leaves its link in its week's bucket: readers take the latest revision's status (#234)
5. Creates new link in "offers.archived" path
6. Creates update tracking link from original to new action

**Access Control:**

- Its creator; an administrator; or, for an organisation's offer, anyone holding ManageListings there (stewarding step 3), so the organisation's other coordinators carry on when its poster leaves. A removed offer takes no change but a restore.

### Get User Offers

```rust
pub fn get_user_offers(user_hash: ActionHash) -> ExternResult<Vec<Record>>
```

Retrieves all offers created by a specific user.

**Parameters:**

- `user_hash`: The action hash of the user profile

**Returns:**

- `Vec<Record>`: Array of offer records created by the user, the latest revision of each one, fetched in one batched read. An item whose latest revision cannot be resolved is left out and logged; the call fails only if the batched read itself fails

### Get Organization Offers

```rust
pub fn get_organization_offers(organization_hash: ActionHash) -> ExternResult<Vec<Record>>
```

Retrieves all offers associated with a specific organization.

**Parameters:**

- `organization_hash`: The action hash of the organization

**Returns:**

- `Vec<Record>`: Array of offer records associated with the organization
- `Error`: If retrieval fails

### Get User Active Offers

```rust
pub fn get_user_active_offers(user_hash: ActionHash) -> ExternResult<Vec<Record>>
```

Retrieves all active offers created by a specific user.

**Parameters:**

- `user_hash`: The action hash of the user profile

**Returns:**

- `Vec<Record>`: Array of active offer records created by the user
- `Error`: If retrieval fails

**Implementation Details:**
- Queries user profile links (`LinkTypes::UserOffers`)
- Filters results to return only active status offers
- Used in "My Listings" views

### Get User Archived Offers

```rust
pub fn get_user_archived_offers(user_hash: ActionHash) -> ExternResult<Vec<Record>>
```

Retrieves all archived offers created by a specific user.

**Parameters:**

- `user_hash`: The action hash of the user profile

**Returns:**

- `Vec<Record>`: Array of archived offer records created by the user
- `Error`: If retrieval fails

**Implementation Details:**
- Queries user profile links (`LinkTypes::UserOffers`)
- Filters results to return only archived status offers
- Used in "My Listings" archived tab

### Get User Removed Offers

```rust
pub fn get_user_removed_offers(user_hash: ActionHash) -> ExternResult<Vec<Record>>
```

The removed offers a user created, the latest revision of each, for My Listings' Removed view.

### Get Offer Creator

```rust
pub fn get_offer_creator(offer_hash: ActionHash) -> ExternResult<Option<ActionHash>>
```

Retrieves the creator of an offer: the User record that posted it. A revision's hash is accepted and resolved to the chain root, where the creator link hangs. Asked with a revision it used to find nothing, and the interface took the revision's author instead, naming whoever last changed the offer as its creator (#692).

**Parameters:**

- `offer_hash`: The action hash of the offer

**Returns:**

- `Option<ActionHash>`: The action hash of the creator user profile, if found
- `Error`: If retrieval fails

### Get Offer Organization

```rust
pub fn get_offer_organization(offer_hash: ActionHash) -> ExternResult<Option<ActionHash>>
```

Retrieves the organization associated with an offer, if any.

**Parameters:**

- `offer_hash`: The action hash of the offer

**Returns:**

- `Option<ActionHash>`: The action hash of the associated organization, if any
- `Error`: If retrieval fails

## Validation Rules

### Offer Validation

- Title must be between 3 and 50 characters.
- Description must be between 10 and 1000 characters. Supports markdown formatting (rendered on frontend with `marked` + `DOMPurify`).
- Exactly one service type, `service_type_hash`, on the entry itself, which the coordinator fills in. Validation (`utils::listings`, #257) requires it on a create, requires it to name a `ServiceType` record, and holds it unchanged on every update. The links between an offer and its service type must match it, in both directions (`service_types_integrity`). Beside it, `service_type_approval` names the `ServiceTypeStatus` entry that approved the type, which the coordinator fills in from the type's current decision. Validation requires it on a create, reads it with `must_get_valid_record`, and checks that it decides this very service type and that its decision is `Approved`; an update carries the same approval. The limit that remains: a type approved and later retired can still be named by its old approval, since that decision stays a valid record. Honest clients refuse a retired type at the coordinator.
- Time preference must be specified.
- Exchange preference must be specified.
- Interaction type must be specified.
- Links array must be present (can be empty).
- **Timeframe, estimate and amount** (#380). A timeframe is a preset or a window of dates. A preset is a turnaround counted from agreeing (its due date is set when the exchange is accepted, however old the listing); a window is calendar dates, and its `start` and `end` are instants, not days: a form that offers a date (part 2 of #370) stores the end of the chosen day in the author's time zone. A window must end after the action that writes it, within 365 days of it, and must not start after it ends. An update that leaves the timeframe as it was is not checked again, so a listing whose window has passed can still be edited; one that changes it is. `time_estimate_hours` is an exact decimal string, checked by `decimal_problem`, and zero is allowed: it is an estimate of the task, not a quantity, and is never exchanged. `amount`, when present, is a quantity: a decimal above zero (`AmountNotPositive`), with a unit (`AmountWithoutUnit`), which is the name of a medium of exchange, as on an agreement; a proposal carries it only when it is in the medium chosen. The rules are in `utils::listing_rules`; the window is checked before the grant, so a refusal names the field.
- **Grant** (#378). An offer carries, in its `grant` field, the grant it rests on, held by its author. Posting one needs a member grant, which acceptance issues. Changing one needs its creator, who carries no grant (or their ModerateListings grant if they hold one, which the app carries only while its organisation is out; any other grant is refused, `CreatorGrantNotModeration`), an admin grant, or, for an organisation's listing, ManageListings there. The rule runs on the entry op, the record op and the op an update's original receives. The coordinator sets the field; it is never taken from the client. An offer is never tombstoned: validation refuses a delete of one and of its own links; it is removed by status (below).

- **Organisation, removal and restore** (stewarding step 3, `utils::listing_authority`). An offer posted for an organisation names its original Organization record and carries the poster's PostForOrganisation grant; an organisation grant with no organisation is refused, and the organisation is fixed from then on. An organisation link from it must join the organisation it names. It cannot be posted `Removed`, and a status reason is at most 500 bytes. A revision moving it to or from `Removed` changes nothing else. Its creator removes it, with or without a reason; anyone else needs ModerateListings, or ManageListings for its organisation, and a reason. A removed offer takes no change but a restore; its creator restores only their own removal, nobody else restores a removal its creator made, and a removal whose grant confers ModerateListings is restored only on ModerateListings. Any other change needs its creator, an admin grant, or ManageListings for its organisation. Deletes are refused.
- **A removal stands until a restore that counted follows it.** Validation sees only the revision an update replaces, not which revision is latest, so readers do not simply take the newest `OfferUpdates` link: a removal no counted update follows wins over any newer revision (a restore is the only update validation lets follow a removal; `utils::listing_authority::latest_revision`). A restore whose author did not count when they wrote it, such as one written past the app on a revoked moderation grant, does not answer the removal. Nor does one not yet readable on the reader's node: the listing reads removed until it arrives. So a creator cannot undo someone else's removal by linking an older revision of their own again, or by branching an edit from one. Each `OfferUpdates` link must point at an `Update` in the chain its base roots, written by that update's author (`check_update_link`). A listing its creator removed is restored only by its creator. A restore always returns it to Active, even one archived before it was removed.
- **Its links are never tombstoned.** The active and archived lists, the creator's user link and the `OfferCreator` link, like the organisation links, refuse every tombstone: the listing stays, removed or not, and so does whose it is. A catalogue list (a service type's or a medium's listings) leaves out a listing whose state cannot be read, with a warning, rather than failing the whole list.

## Client Integration

The UI integrates with the Offers zome through a layered architecture designed for clarity, testability, and robust asynchronous operations using Effect TS:

1.  **UI Components (`.svelte` files):** Users interact with Svelte components. These components subscribe to reactive state from an `OffersStore` and trigger actions by calling methods on this store.
2.  **Offers Store (`offers.store.svelte.ts`):** This Svelte 5 store, built with runes (`$state`, `$derived`, `$effect`), manages the reactive state related to offers (e.g., lists of offers, loading states, errors). It orchestrates user actions by creating and running Effect pipelines. These pipelines typically involve:
    - Calling methods on the `OffersService`.
    - Handling success and error outcomes.
    - Updating the store's reactive state.
    - Managing caching (`EntityCache`) and cross-store communication (`storeEventBus`).
      The store is instantiated as a singleton using a factory pattern, as detailed in `effect-patterns.md`.
3.  **Offers Service (`offers.service.ts`):** This service encapsulates all direct communication with the Holochain "offers" zome. It wraps zome calls within Effect computations, providing typed errors (`OfferError`) and abstracting the raw Holochain client interactions. It depends on the `HolochainClientServiceTag` for actual zome calls.
4.  **Holochain Zome (`offers_coordinator`):** The backend Rust zome executes the core business logic.

This pattern ensures a clean separation of concerns and leverages Effect TS for managing all side effects, asynchronous flows, and dependencies.

### Offers Service

The `OffersService` acts as a crucial bridge between the UI's state management layer (stores) and the Holochain backend. It encapsulates all direct calls to the "offers" zome functions. Key characteristics include:

- **Effect-based Operations:** All methods return `Effect` types, allowing for composable, lazy, and robust asynchronous operations. This aligns with the patterns in `effect-patterns.md`.
- **Typed Errors:** Zome call failures or business logic errors are mapped to a specific `OfferError` type, providing clear and typed error handling.
- **Abstraction of Holochain Client:** It hides the complexities of `AppWebsocket.callZome`, offering a cleaner API to the rest of the frontend.
- **Dependency Injection:** The service itself is typically provided as an Effect `Layer` and depends on the `HolochainClientServiceTag` (which provides the actual Holochain client instance) for its operations.

The service interface is defined as follows:

```typescript
export type OffersService = {
  createOffer: (
    offer: OfferInDHT,
    organizationHash?: ActionHash,
  ) => Effect<never, OfferError, Record>;
  getLatestOfferRecord: (
    originalActionHash: ActionHash,
  ) => Effect<never, OfferError, Record | null>;
  getLatestOffer: (
    originalActionHash: ActionHash,
  ) => Effect<never, OfferError, OfferInDHT | null>;
  updateOffer: (
    originalActionHash: ActionHash,
    previousActionHash: ActionHash,
    updatedOffer: OfferInDHT,
  ) => Effect<never, OfferError, Record>;
  // Active/Archived queries
  getActiveOffersRecords: () => Effect<never, OfferError, Record[]>;
  getArchivedOffersRecords: () => Effect<never, OfferError, Record[]>;
  getUserActiveOffersRecords: (
    userHash: ActionHash,
  ) => Effect<never, OfferError, Record[]>;
  getUserArchivedOffersRecords: (
    userHash: ActionHash,
  ) => Effect<never, OfferError, Record[]>;
  // User and organization queries
  getUserOffersRecords: (
    userHash: ActionHash,
  ) => Effect<never, OfferError, Record[]>;
  getOrganizationOffersRecords: (
    organizationHash: ActionHash,
  ) => Effect<never, OfferError, Record[]>;
  // Management operations
  removeOffer: (offerHash: ActionHash, reason?: string | null) => Effect<never, OfferError, Record>;
  restoreOffer: (offerHash: ActionHash, reason?: string | null) => Effect<never, OfferError, Record>;
  archiveOffer: (offerHash: ActionHash) => Effect<never, OfferError, boolean>;
};
```

### Offers Store

The `OffersStore` is the primary interface for UI components to interact with offer-related data and operations. It follows the Effect-driven Svelte store pattern detailed in `effect-patterns.md`:

- **Factory Pattern & Singleton Instantiation:** The store is created by a factory function that returns an Effect. This Effect, when run once with necessary dependencies (like `OffersServiceTag`, `EntityCacheTag`, `StoreEventBusTag`), produces a singleton store instance.
- **Reactive State with Svelte 5 Runes:** Internal state (e.g., `offers: $state([])`, `loading: $state(false)`, `error: $state(null)`) is managed using Svelte 5 runes for fine-grained reactivity.
- **Effect-returning Methods:** Public methods (e.g., `createOffer`, `getAllOffers`) return `Effect` types. UI components call these methods and then run the returned Effect (e.g., using `E.runPromise(store.createOffer(...))`).
- **Orchestration:** The store methods orchestrate calls to the `OffersService`, handle caching logic using `EntityCache`, manage loading/error states, and emit/listen to events via `storeEventBus` for cross-store synchronization.
- **`ServiceType` Handling:**
  - When creating or updating offers, the `OfferInDHT` object passed to store methods will include `service_type_action_hashes`. These hashes are typically sourced from UI components like a `ServiceTypeSelector` which might interact with a `ServiceTypesStore`.
  - For displaying offers, the store might fetch `ServiceType` details (names, descriptions) based on the stored `service_type_action_hashes`, potentially by coordinating with a `ServiceTypesStore` or by including resolved data in its `UIOffer` type.

The store interface is defined as:

```typescript
// Assuming UIOffer is a type that might include resolved ServiceType names for display
// and OfferInDHT is the TypeScript equivalent of the Rust Offer struct.
import type { ActionHash, Record } from "@holochain/client";
import type { Effect } from "@effect/io/Effect";
import type {
  EntityCache,
  EntityCacheTag,
} from "$lib/utils/entityCache.effect"; // Example path
import type { StoreEventBusTag } from "$lib/utils/eventBus.effect"; // Example path
import type {
  OffersServiceTag,
  OfferError,
} from "$lib/services/zomes/offers.service"; // Example path
import type { ServiceType } from "$lib/types/holochain/service_types"; // Example path
import type {
  OfferInDHT,
  TimePreference,
  ExchangePreference,
  InteractionType,
} from "$lib/types/holochain/offers"; // Example path

export type OfferStoreError =
  | OfferError
  | /* other store-specific errors */ Error;

export type UIOffer = OfferInDHT & {
  original_action_hash: ActionHash; // Ensure original_action_hash is part of UIOffer
  resolvedServiceTypes?: ServiceType[];
  // Potentially other UI-specific fields like creator profile, organization details
};

export type OffersStore = {
  // Reactive State (actual implementation uses $state internally, accessed via store.offers() etc.)
  readonly offers: UIOffer[];
  readonly activeOffers: UIOffer[];      // Active offers only
  readonly archivedOffers: UIOffer[];    // Archived offers only
  readonly loading: boolean;
  readonly error: string | null;
  readonly cache: EntityCache<UIOffer>;

  // Active/Archived query methods
  getActiveOffers: () => Effect<
    OffersServiceTag | EntityCacheTag | StoreEventBusTag,
    OfferStoreError,
    UIOffer[]
  >;
  getArchivedOffers: () => Effect<
    OffersServiceTag | EntityCacheTag | StoreEventBusTag,
    OfferStoreError,
    UIOffer[]
  >;

  // Methods returning Effects
  getLatestOffer: (
    originalActionHash: ActionHash,
  ) => Effect<
    OffersServiceTag | EntityCacheTag,
    OfferStoreError,
    UIOffer | null
  >;
  getUserOffers: (
    userHash: ActionHash,
  ) => Effect<OffersServiceTag | EntityCacheTag, OfferStoreError, UIOffer[]>;
  getUserActiveOffers: (
    userHash: ActionHash,
  ) => Effect<OffersServiceTag | EntityCacheTag, OfferStoreError, UIOffer[]>;
  getUserArchivedOffers: (
    userHash: ActionHash,
  ) => Effect<OffersServiceTag | EntityCacheTag, OfferStoreError, UIOffer[]>;
  getOrganizationOffers: (
    organizationHash: ActionHash,
  ) => Effect<OffersServiceTag | EntityCacheTag, OfferStoreError, UIOffer[]>;
  createOffer: (
    offer: OfferInDHT,
    organizationHash?: ActionHash,
  ) => Effect<OffersServiceTag | StoreEventBusTag, OfferStoreError, Record>;
  updateOffer: (
    originalActionHash: ActionHash,
    previousActionHash: ActionHash,
    updatedOffer: OfferInDHT,
  ) => Effect<OffersServiceTag | StoreEventBusTag, OfferStoreError, Record>;
  removeOffer: (
    offerHash: ActionHash,
    reason?: string | null,
  ) => Effect<OffersServiceTag | StoreEventBusTag, OfferStoreError, void>;
  restoreOffer: (
    offerHash: ActionHash,
    reason?: string | null,
  ) => Effect<OffersServiceTag | StoreEventBusTag, OfferStoreError, void>;
  archiveOffer: (
    offerHash: ActionHash,
  ) => Effect<OffersServiceTag | StoreEventBusTag, OfferStoreError, void>;
  invalidateCache: () => Effect<never, never, void>;
};
```

Key implementation aspects include:

- **Svelte 5 runes (`$state`, `$derived`, `$effect`)** for reactive state management.
- **`EntityCache`** for caching fetched data to reduce backend calls and manage data consistency.
- **`storeEventBus`** for cross-store communication (e.g., invalidating related caches in other stores upon creation/update/deletion of an offer) and state synchronization.
- **`Effect`** for robust error handling, composable asynchronous operations, and managing dependencies via `Context.Tag` and `Layer`.

## hREA Integration

Offers are designed to integrate with the hREA economic model as follows:

- Offers are mapped to hREA `Proposals` (or `Intents` depending on the specific hREA mapping interpretation, typically `Proposals`).
- The `ServiceType` entries linked to an Offer (via `service_type_action_hashes`) are mapped to hREA `ResourceSpecifications`. These `ServiceTypes` define the skills or services being offered.
- Offer process states align with hREA economic process states

## Usage Examples

### Creating an Offer

```typescript
// Using the offers store
// Assume serviceTypeActionHash1, serviceTypeActionHash2 are ActionHashes of approved ServiceTypes
// obtained from a ServiceTypeSelector component or ServiceTypesStore.
// OfferInDHT should match the Rust struct definition, excluding fields auto-set by the zome (like creator, timestamp).
const newOfferData: OfferInDHT = {
  title: "Svelte & Effect TS Expertise Available",
  description:
    "Offering development services for Holochain frontends using Svelte 5, Effect TS, and TailwindCSS. Can help build reactive UIs and integrate with Holochain zomes.",
  service_type_action_hashes: [serviceTypeActionHash1, serviceTypeActionHash2],
  time_preference: TimePreference.Afternoon, // Ensure TimePreference enum/type is imported/available
  exchange_preference: ExchangePreference.Exchange, // Ensure ExchangePreference enum/type is imported/available
  interaction_type: InteractionType.Virtual, // Ensure InteractionType enum/type is imported/available
  // time_zone, links are optional or can be set as needed
  time_zone: "America/New_York",
  links: ["https://linkedin.com/in/myprofile"],
};

// For a personal offer
const result = await pipe(offersStore.createOffer(newOffer), E.runPromise);

// For an organization offer
const result = await pipe(
  offersStore.createOffer(newOffer, organizationHash),
  E.runPromise,
);
```

### Getting Active Offers

```typescript
// Using the offers store
const activeOffers = await pipe(offersStore.getActiveOffers(), E.runPromise);
```

### Getting Archived Offers

```typescript
// Using the offers store
const archivedOffers = await pipe(offersStore.getArchivedOffers(), E.runPromise);
```

### Archiving an Offer

```typescript
// Using the offers store
await pipe(offersStore.archiveOffer(offerHash), E.runPromise);
```

### Updating an Offer

```typescript
// Using the offers store
const updatedOffer: OfferInDHT = {
  ...existingOffer,
  title: "Updated title",
  description: "Updated description",
};

const result = await pipe(
  offersStore.updateOffer(
    existingOffer.original_action_hash,
    existingOffer.previous_action_hash,
    updatedOffer,
  ),
  E.runPromise,
);
```

### Removing an Offer

```typescript
// Using the offers store: hidden from public lists, kept, restorable
await pipe(offersStore.removeOffer(offerHash, 'Duplicate of another listing'), E.runPromise);
```
