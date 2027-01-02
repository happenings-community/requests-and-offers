# Mediums of Exchange Zome (`mediums_of_exchange_integrity`, `mediums_of_exchange_coordinator`)

## 1. Overview

- **Purpose**: Manages the lifecycle of `MediumOfExchange` entries, which define various payment methods and value exchange mechanisms within the requests and offers ecosystem. Supports both traditional currencies (USD, EUR) and alternative exchange systems (Pay It Forward, Local Exchange Trading Systems, Time Banking, etc.).
- **Status**: Complete implementation with approval workflow, entity linking, and cross-zome integration operational
- **Approval Workflow**: Implements a moderation process for `MediumOfExchange` entries, involving user suggestions, admin review, and approval/rejection states (`pending`, `approved`, `rejected`). Only `approved` mediums can be actively used in requests and offers.
- **Exchange Type Classification**: Supports two types of mediums - "base" categories (foundational exchange systems) and "currency" types (specific monetary units)
- **Cross-Zome Integration**: Full integration with `requests_coordinator` and `offers_coordinator` for bidirectional linking
- **Zome Structure**:
  - `mediums_of_exchange_integrity`: Handles data validation, entry definitions, and validation rules.
  - `mediums_of_exchange_coordinator`: Provides externally callable functions for business logic, interacting with the integrity zome and managing data flows.

## Coordinator externs

Every `#[hdk_extern]` in `zomes/coordinator/mediums_of_exchange/src/medium_of_exchange.rs`, `zomes/coordinator/mediums_of_exchange/src/lib.rs`, with its signature.

```rust
pub fn suggest_medium_of_exchange(input: MediumOfExchangeInput) -> ExternResult<Record>
pub fn create_medium_of_exchange(input: MediumOfExchangeInput) -> ExternResult<Record>
pub fn update_medium_of_exchange(input: UpdateMediumOfExchangeInput) -> ExternResult<Record>
pub fn delete_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<()>
pub fn get_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<Option<Record>>
pub fn get_latest_medium_of_exchange_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>>
pub fn resolve_to_original(action_hash: ActionHash) -> ExternResult<ActionHash>
pub fn get_all_mediums_of_exchange(_: ()) -> ExternResult<Vec<Record>>
pub fn get_pending_mediums_of_exchange(_: ()) -> ExternResult<Vec<Record>>
pub fn get_approved_mediums_of_exchange(_: ()) -> ExternResult<Vec<Record>>
pub fn get_rejected_mediums_of_exchange(_: ()) -> ExternResult<Vec<Record>>
pub fn approve_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<()>
pub fn reject_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<()>
pub fn get_requests_for_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<Vec<Record>>
pub fn get_offers_for_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<Vec<Record>>
pub fn get_medium_of_exchange_for_entity(input: GetMediumOfExchangeForEntityInput) -> ExternResult<Option<ActionHash>>
pub fn link_to_medium_of_exchange(input: MediumOfExchangeLinkInput) -> ExternResult<()>
pub fn unlink_from_medium_of_exchange(input: MediumOfExchangeLinkInput) -> ExternResult<()>
pub fn update_medium_of_exchange_links(input: UpdateMediumOfExchangeLinksInput) -> ExternResult<()>
pub fn get_mediums_of_exchange_for_entity(input: GetMediumOfExchangeForEntityInput) -> ExternResult<Vec<ActionHash>>
pub fn delete_all_medium_of_exchange_links_for_entity(input: GetMediumOfExchangeForEntityInput) -> ExternResult<()>
pub fn is_medium_of_exchange_approved(medium_of_exchange_hash: ActionHash) -> ExternResult<bool>
```

Callbacks the conductor runs, and the remote-signal entry point:

```rust
pub fn init(_: ()) -> ExternResult<InitCallbackResult>
#[hdk_extern(infallible)]
pub fn post_commit(committed_actions: Vec<SignedActionHashed>)
```

## 2. Integrity Zome (`mediums_of_exchange_integrity`)

### 2.1. Entry Types

#### `MediumOfExchange`

The `MediumOfExchange` entry defines a specific payment method or value exchange mechanism.

```rust
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct MediumOfExchange {
  /// Unique identifier (e.g., 'EUR', 'USD', 'TIME', 'LOCAL')
  pub code: String,
  /// Human-readable name (e.g., 'Euro', 'US Dollar', 'Time Banking', 'Local Currency')
  pub name: String,
  /// Detailed description of the medium of exchange
  pub description: Option<String>,
  /// Exchange type: "base" (foundational categories) or "currency" (specific monetary units)
  pub exchange_type: String,
  /// ID of corresponding hREA ResourceSpecification (only for approved)
  pub resource_spec_hrea_id: Option<String>,
}
```

### 2.2. Validation Rules

- **`MediumOfExchange` Entry:**
  - `code`: Must not be empty. Serves as unique identifier.
  - `name`: Must not be empty. Human-readable display name.
  - `description`: Optional field for detailed explanation.
  - `exchange_type`: Must be either "base" or "currency". Validated strictly.
  - `resource_spec_hrea_id`: Optional initially (for suggested state), set during approval.
- **Grant** (#378): a `MediumOfExchange` carries, in its `grant` field, the grant it rests on, held by its author. A create needs an admin grant, or else a member grant: an accepted member suggests a medium and it waits for an administrator. An update needs an admin grant. The rule runs on the entry op, the record op and the op an update's original receives. The coordinator sets the field; it is never taken from the client.
- **Deletes**: a delete carries no entry, so no grant. `delete_medium_of_exchange` checks for an administrator in the coordinator; validation does not check a tombstone (see `documentation/architecture/validation.md`).

### 2.3. Link Types

- **`AllMediumsOfExchange`**
  - **Base**: `Path` anchor (e.g., `mediums_of_exchange`).
  - **Target**: `ActionHash` of a `MediumOfExchange` entry.
  - **Purpose**: Links all medium of exchange entries for global access.

- **`MediumOfExchangeUpdates`**
  - **Base**: `ActionHash` of original `MediumOfExchange` entry.
  - **Target**: `ActionHash` of updated `MediumOfExchange` entry.
  - **Purpose**: Links original entries to their updates for version tracking.

- **`MediumOfExchangeToRequest`**
  - **Base**: `ActionHash` of a `MediumOfExchange` entry.
  - **Target**: `ActionHash` of a `Request` entry.
  - **Purpose**: Links approved mediums to requests that accept them.

- **`RequestToMediumOfExchange`**
  - **Base**: `ActionHash` of a `Request` entry.
  - **Target**: `ActionHash` of a `MediumOfExchange` entry.
  - **Purpose**: Bidirectional link from requests to their accepted mediums.

- **`MediumOfExchangeToOffer`**
  - **Base**: `ActionHash` of a `MediumOfExchange` entry.
  - **Target**: `ActionHash` of an `Offer` entry.
  - **Purpose**: Links approved mediums to offers that provide them.

- **`OfferToMediumOfExchange`**
  - **Base**: `ActionHash` of an `Offer` entry.
  - **Target**: `ActionHash` of a `MediumOfExchange` entry.
  - **Purpose**: Bidirectional link from offers to their provided mediums.

## 3. Coordinator Zome (`mediums_of_exchange_coordinator`)

### 3.1. Path Anchors Used

- **Global Anchor (Static Path):**
  - `mediums_of_exchange`: For linking all medium of exchange entries.
- **Status Anchors (Static Paths):**
  - `mediums_of_exchange.status.pending`: For `MediumOfExchange` entries awaiting admin review.
  - `mediums_of_exchange.status.approved`: For `MediumOfExchange` entries approved by an admin and usable in requests/offers.
  - `mediums_of_exchange.status.rejected`: For `MediumOfExchange` entries rejected by an admin.

### 3.2. Key Functions

Input/Output structs are defined in Rust for type safety and clarity.

#### User-Facing Functions

- **`suggest_medium_of_exchange(input: MediumOfExchangeInput) -> ExternResult<Record>`**
  - **Description**: Allows accepted users to suggest new `MediumOfExchange` entries. Non-admin users can only suggest "currency" types.
  - **Actions**:
    1.  Validates user is accepted or administrator.
    2.  Ensures non-admin users can only suggest "currency" exchange types.
    3.  Creates a new `MediumOfExchange` entry with `resource_spec_hrea_id` set to None.
    4.  Links the entry to the global `mediums_of_exchange` anchor.
    5.  Links the entry to the `mediums_of_exchange.status.pending` anchor.
  - **Access Control**: Accepted users and administrators.
  - **Returns**: The `Record` of the newly created `MediumOfExchange` entry.

#### Administrative Functions

- **`create_medium_of_exchange(input: MediumOfExchangeInput) -> ExternResult<Record>`**
  - **Description**: Allows administrators to directly create and approve `MediumOfExchange` entries of any type.
  - **Actions**:
    1.  Creates a new `MediumOfExchange` entry.
    2.  Links the entry to the global `mediums_of_exchange` anchor.
    3.  Links the entry directly to the `mediums_of_exchange.status.approved` anchor.
  - **Access Control**: Admin only.
  - **Returns**: The `Record` of the newly created and approved `MediumOfExchange` entry.

- **`approve_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<()>`**
  - **Description**: Allows an administrator to approve a `MediumOfExchange` that is currently `pending`.
  - **Actions**:
    1.  Validates that `medium_of_exchange_hash` points to an existing `MediumOfExchange` entry.
    2.  Creates placeholder hREA ResourceSpecification ID (format: `hrea_resource_spec_{code}`).
    3.  Updates the entry with the hREA ResourceSpecification ID.
    4.  Removes from all status paths and links to `mediums_of_exchange.status.approved`.
  - **Access Control**: Admin only.
  - **Returns**: Success confirmation.

- **`reject_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<()>`**
  - **Description**: Allows an administrator to reject a `MediumOfExchange`.
  - **Actions**:
    1.  Validates `medium_of_exchange_hash`.
    2.  Removes from all status paths.
    3.  Links to `mediums_of_exchange.status.rejected`.
  - **Access Control**: Admin only.
  - **Returns**: Success confirmation.

- **`update_medium_of_exchange(input: UpdateMediumOfExchangeInput) -> ExternResult<Record>`**
  - **Description**: Allows an administrator to update an existing `MediumOfExchange`.
  - **Actions**:
    1.  Validates admin permissions and entry existence.
    2.  Creates update entry.
    3.  Creates update link for version tracking.
  - **Access Control**: Admin only.
  - **Returns**: The `Record` of the updated `MediumOfExchange` entry.

- **`delete_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<()>`**
  - **Description**: Allows an administrator to delete a `MediumOfExchange` entry.
  - **Actions**:
    1.  Validates admin permissions and entry existence.
    2.  Removes from all status paths.
    3.  Deletes the entry.
  - **Access Control**: Admin only.
  - **Returns**: Success confirmation.

#### Getter Functions

- **`get_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<Option<Record>>`**
  - **Description**: Retrieves a specific `MediumOfExchange` entry by its `ActionHash`.
  - **Access Control**: Public.
  - **Returns**: `Some(Record)` if found, `None` otherwise.

- **`get_latest_medium_of_exchange_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>>`**
  - **Description**: Gets the latest version of a medium of exchange given the original action hash, or any revision's, which it resolves to the chain root first (#229).
  - **Access Control**: Public.
  - **Returns**: Latest version `Record` or original if no updates.

- **`resolve_to_original(action_hash: ActionHash) -> ExternResult<ActionHash>`**
  - **Description**: The chain root of any revision hash. It is not specific to mediums of exchange.

- **`get_medium_of_exchange_for_entity(input: GetMediumOfExchangeForEntityInput) -> ExternResult<Option<ActionHash>>`**
  - **Description**: The first medium of exchange a request or offer names, or `None`.

- **`get_all_mediums_of_exchange() -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all `MediumOfExchange` entries regardless of status.
  - **Access Control**: Public.
  - **Returns**: A vector of `Record`s.

- **`get_pending_mediums_of_exchange() -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all `MediumOfExchange` entries currently linked to the `mediums_of_exchange.status.pending` anchor.
  - **Access Control**: Admin only.
  - **Returns**: A vector of `Record`s: the latest revision of each one, fetched in one batched read. An item whose latest revision cannot be resolved is left out and logged; the call fails only if the batched read itself fails.

- **`get_approved_mediums_of_exchange() -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all `MediumOfExchange` entries currently linked to the `mediums_of_exchange.status.approved` anchor.
  - **Access Control**: Public (essential for UI selectors).
  - **Returns**: A vector of `Record`s: the latest revision of each one, fetched in one batched read. An item whose latest revision cannot be resolved is left out and logged; the call fails only if the batched read itself fails.

- **`get_rejected_mediums_of_exchange() -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all `MediumOfExchange` entries currently linked to the `mediums_of_exchange.status.rejected` anchor.
  - **Access Control**: Admin only.
  - **Returns**: A vector of `Record`s: the latest revision of each one, fetched in one batched read. An item whose latest revision cannot be resolved is left out and logged; the call fails only if the batched read itself fails.

#### Entity Linking Functions

- **`link_to_medium_of_exchange(input: MediumOfExchangeLinkInput) -> ExternResult<()>`**
  - **Description**: Creates bidirectional links between an approved medium of exchange and a request or offer.
  - **Validation**: Verifies the medium of exchange is approved before linking.
  - **Access Control**: Public (for linking approved mediums).
  - **Returns**: Success confirmation.

- **`unlink_from_medium_of_exchange(input: MediumOfExchangeLinkInput) -> ExternResult<()>`**
  - **Description**: Removes bidirectional links between a medium of exchange and a request or offer.
  - **Access Control**: Public.
  - **Returns**: Success confirmation.

- **`update_medium_of_exchange_links(input: UpdateMediumOfExchangeLinksInput) -> ExternResult<()>`**
  - **Description**: Updates all medium of exchange links for a request or offer, efficiently adding new links and removing outdated ones.
  - **Access Control**: Public.
  - **Returns**: Success confirmation.

- **`get_mediums_of_exchange_for_entity(input: GetMediumOfExchangeForEntityInput) -> ExternResult<Vec<ActionHash>>`**
  - **Description**: Gets all medium of exchange hashes linked to a request or offer.
  - **Access Control**: Public.
  - **Returns**: Vector of `ActionHash`es.

- **`delete_all_medium_of_exchange_links_for_entity(input: GetMediumOfExchangeForEntityInput) -> ExternResult<()>`**
  - **Description**: Deletes all medium of exchange links for a request or offer (used when deleting the entity).
  - **Access Control**: Public.
  - **Returns**: Success confirmation.

#### Cross-Entity Discovery Functions

- **`get_requests_for_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all requests linked to a specific medium of exchange. A link whose record no longer reads is skipped, so one deleted listing does not fail the list.
  - **Access Control**: Public.
  - **Returns**: A vector of Request `Record`s.

- **`get_offers_for_medium_of_exchange(medium_of_exchange_hash: ActionHash) -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all offers linked to a specific medium of exchange. A link whose record no longer reads is skipped, as for requests.
  - **Access Control**: Public.
  - **Returns**: A vector of Offer `Record`s.

#### Utility Functions

- **`is_medium_of_exchange_approved(medium_of_exchange_hash: ActionHash) -> ExternResult<bool>`**
  - **Description**: Checks if a medium of exchange is approved (for internal use and validation).
  - **Access Control**: Public.
  - **Returns**: Boolean indicating approval status.

### 3.3. Cross-Zome Interactions

- **Called by `requests_coordinator` and `offers_coordinator`:**
  - To validate that `MediumOfExchange` ActionHashes provided during `Request`/`Offer` creation/update correspond to _approved_ `MediumOfExchange`s.
  - Entity linking operations to associate requests/offers with their accepted/provided mediums.

- **Integration with `administration` zome:**
  - Uses admin validation functions to check permissions for approval/rejection operations.
  - Leverages user acceptance status for suggestion permissions.

## 4. Testing Status

### Backend Tests (Sweettest)

- ✅ Medium of exchange CRUD operations and status management
- ✅ Exchange type validation ("base" vs "currency")
- ✅ Approval workflow (suggest, approve, reject)
- ✅ Entity linking with requests and offers
- ✅ Bidirectional link management and cleanup
- ✅ Admin permission validation and access control
- ✅ Cross-entity discovery functionality
- ✅ Update and version tracking

### Frontend Integration

- ✅ **Effect-TS Service Layer**: Complete with all zome functions exposed
- ✅ **Reactive Svelte Store**: Full state management with caching and event bus
- ✅ **UI Components**: Enhanced form and selector components with categorization
- ✅ **Cross-Store Integration**: Requests and offers stores enhanced with medium linking
- ✅ **Test Coverage**: All unit tests passing (part of 343 total test suite across 20 files)

## 5. Implementation Notes

### Performance Considerations

- Path anchor indexing provides efficient status-based queries
- Bidirectional linking enables fast cross-entity discovery
- Caching implemented at service and store levels
- Status transition operations optimized to remove from all paths before setting new status

### Data Integrity

- Only approved medium of exchange entries can be linked to requests/offers
- Exchange type validation ensures consistency ("base" vs "currency")
- Author validation prevents unauthorized updates/deletes
- Cross-zome validation ensures link consistency

### User Experience

- **Exchange Type Classification**: Clear distinction between foundational categories and specific currencies
- **Suggestion Workflow**: Users can contribute new mediums for community approval
- **Permission-Based Access**: Different capabilities for users vs administrators
- **Visual Categorization**: Enhanced UI with base categories (📂) and currencies (💰)

### hREA Integration

- `MediumOfExchange` entries map to hREA **ResourceSpecification** (not `EconomicResource`). A ResourceSpecification defines the *type* of value exchange — it is a template referenced by the reciprocal Intent inside a Proposal. Concrete resource instances (`EconomicResource`) are never created from Mediums of Exchange directly; they arise only from Economic Events in a completed exchange lifecycle.
- The `resource_spec_hrea_id` field stores the ID of the corresponding hREA ResourceSpecification, set during approval by the hREA store.

### Exchange Type System

- **"base"**: Foundational exchange categories (Pay It Forward, LETS, Time Banking)
- **"currency"**: Specific monetary units (USD, EUR, Bitcoin, Local Currency)
- **User Restrictions**: Non-admin users can only suggest "currency" types
- **Admin Capabilities**: Full access to create both "base" and "currency" types

## 6. Security Considerations

### Access Control Matrix

| Operation               | User | Accepted User | Administrator |
| ----------------------- | ---- | ------------- | ------------- |
| Suggest Currency        | ❌   | ✅            | ✅            |
| Suggest Base Type       | ❌   | ❌            | ✅            |
| Create Direct           | ❌   | ❌            | ✅            |
| View Approved           | ✅   | ✅            | ✅            |
| View Pending            | ❌   | ❌            | ✅            |
| Approve/Reject          | ❌   | ❌            | ✅            |
| Update/Delete           | ❌   | ❌            | ✅            |
| Link to Requests/Offers | ❌   | ✅            | ✅            |

### Validation Layers

- **Entry Validation**: Field presence and format validation
- **Permission Validation**: the grant a create or an update carries, checked by integrity validation (section 2.2); acceptance status and the operations in the matrix above, checked by the coordinator
- **Business Logic Validation**: Exchange type restrictions and approval status verification
- **Link Validation**: Only approved mediums can be linked to entities

This comprehensive documentation provides complete technical coverage of the Mediums of Exchange zome, from backend Rust implementation through validation rules and cross-zome integration patterns.
