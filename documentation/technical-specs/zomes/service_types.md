# Service Types Zome (`service_types_integrity`, `service_types_coordinator`)

> **Out of date:** The admin and classification functions below do not exist, and several real externs are missing. Tracked in [#478](https://github.com/happenings-community/requests-and-offers/issues/478).

## 1. Overview

- **Purpose**: Manages the lifecycle of `ServiceType` entries. These entries define the categories or types of services, skills, or resources that can be requested or offered within the application. This zome is crucial for classifying and discovering requests and offers.
- **Status**: Full validation workflow, tag-based discovery, and cross-zome integration operational
- **Validation Workflow**: Implements a moderation process for `ServiceType` entries, involving user suggestions, admin review, and approval/rejection states (`pending`, `approved`, `rejected`). Only `approved` service types can be actively used in new requests and offers.
- **Tag-Based Discovery**: Comprehensive tagging system with path anchor indexing for efficient search, filtering, and cross-entity discovery
- **Cross-Zome Integration**: Full integration with `requests_coordinator` and `offers_coordinator` for tag-based discovery
- **Zome Structure**:
  - `service_types_integrity`: Handles data validation, entry definitions, and link type rules.
  - `service_types_coordinator`: Provides externally callable functions for business logic, interacting with the integrity zome and managing data flows.

### hREA Mapping

In the hREA/ValueFlows ontology, `ServiceType` entries map to **ResourceSpecification** (not `EconomicResource`). A ResourceSpecification defines the *type* of service — it is a template referenced by Intents inside Proposals. Concrete resource instances (`EconomicResource`) are never created directly from Service Types; they only arise as the result of Economic Events in a completed exchange lifecycle.

## 2. Integrity Zome (`service_types_integrity`)

### 2.1. Entry Types

#### `ServiceType`

The `ServiceType` entry defines a specific type of service or skill with technical classification.

```rust
#[hdk_entry_helper]
#[derive(Clone, PartialEq)]
pub struct ServiceType {
    pub name: String,        // E.g., "Web Development", "Graphic Design", "Childcare"
    pub description: String, // A brief explanation of the service type (supports markdown, rendered on frontend with `marked` + `DOMPurify`)
    pub technical: bool,     // Technical vs non-technical classification
    // REMOVED: pub tags: Vec<String> - Tags functionality has been removed as per issue #49
    // pub category: Option<String>, // Optional: A broader category, e.g., "Technology", "Creative Arts"
                                  // Decision: Currently not implemented, technical field provides classification.
}
```

### 2.2. Validation Rules

- **`ServiceType` Entry:**
  - `name`: Must not be empty. Max length (e.g., 100 chars) can be enforced.
  - `description`: Must not be empty. Max length (e.g., 500 chars) can be enforced.
  - `technical`: Boolean field for technical classification (no validation needed).
- **Grant** (#378): a `ServiceType` carries, in its `grant` field, the grant it rests on, held by its author. A create needs an admin grant, or else a member grant: an accepted member suggests a service type and it waits for an administrator. An update needs an admin grant. The rule runs on the entry op, the record op and the op an update's original receives. The coordinator sets the field; it is never taken from the client.
- **Deletes**: a delete carries no entry, so no grant. `delete_service_type` checks for an administrator in the coordinator; validation does not check a tombstone (see `documentation/architecture/validation.md`).

### 2.3. Link Types

- **`ServiceTypeStatusAnchorToServiceType`**
  - **Base**: `Path` anchor (e.g., `service_types.status.pending`).
  - **Target**: `ActionHash` of a `ServiceType` entry.
  - **Link Tag**: `ActionHash` of the `ServiceType` (for easy retrieval/deduplication) or a `Timestamp` for ordering.
  - **Purpose**: Connects `ServiceType` entries to their current validation status (`pending`, `approved`, `rejected`).

- **`TechnicalClassificationAnchorToServiceType`** (NEW)
  - **Base**: `Path` anchor (e.g., `service_types.classification.technical` or `service_types.classification.non_technical`).
  - **Target**: `ActionHash` of an _approved_ `ServiceType` entry.
  - **Link Tag**: `ActionHash` of the `ServiceType`.
  - **Purpose**: Enables filtering approved service types by technical classification.

- **`ServiceTypeUpdates`**
  - From a service type's original record to a revision of it (`check_update_link`), linked by the revision's author; never tombstoned.
  - Readers take the newest revision whose author counted, on the admin grant it carries, just before writing it (ruling 61, `utils::grants::latest_counted_revision`), else the original; so neither a member's own suggestion nor a revision by an administrator since removed or suspended is read as the latest. Catalogue revisions keep this check, though status revisions are read as written: it is one bounded step a revision (the author's grant, whether it was revoked, and whether its holder was accepted by the newest status revision written before it, read as written, with the consent walk capped at 8), not a reconstruction of status history, and it stops a revision dated ahead by an administrator since removed from standing as the latest.

**REMOVED LINK TYPES :**

- ~~`TagAnchorToServiceType`~~ - Tags functionality completely removed
- ~~`AllTagsAnchorToTagString`~~ - Tags functionality completely removed

(Note: `RequestToServiceType` and `OfferToServiceType` links are defined in their respective zomes but are crucial for understanding how `ServiceTypes` are consumed. These links should only target _approved_ `ServiceType` entries.)

**The four links between a service type and the listings that name it (`ServiceTypeToRequest`, `RequestToServiceType`, `ServiceTypeToOffer`, `OfferToServiceType`) are never tombstoned** (#234). A listing's entry names its service type, which never changes (#257); a removal leaves the links (readers leave a removed listing out, ruling 51); and a retired service type stays named by its listings. `unlink_from_service_type` and `delete_all_service_type_links_for_entity` refuse with `CatalogueError::ListingLinksStay`. An approved service type leaves the lists only by being retired (`delete_service_type`), which tells the authors of its listings; `reject_service_type` is for a pending suggestion, and `reject_approved_service_type` was removed (#234).

## 3. Coordinator Zome (`service_types_coordinator`)

### 3.1. Path Anchors Used

- **Status Anchors (Static Paths):**
  - `service_types.status.pending`: For `ServiceType` entries awaiting admin review.
  - `service_types.status.approved`: For `ServiceType` entries approved by an admin and usable in requests/offers.
  - `service_types.status.rejected`: For `ServiceType` entries rejected by an admin.
- **Technical Classification Anchors (Static Paths - NEW):**
  - `service_types.classification.technical`: For indexing technical service types.
  - `service_types.classification.non_technical`: For indexing non-technical service types.

**REMOVED ANCHORS :**

- ~~`service_types.tags.{url_encoded_tag_string}`~~ - Tags functionality completely removed
- ~~`service_types.all_tags`~~ - Tags functionality completely removed

### 3.2. Key Functions

Input/Output structs (e.g., `SuggestServiceTypeInput`) are defined in Rust for clarity.

#### User-Facing Functions

- **`suggest_service_type(input: ServiceType) -> ExternResult<Record>`**
  - **Description**: Allows any authenticated user to suggest a new `ServiceType`.
  - **Actions**:
    1.  Creates a new `ServiceType` entry with the provided `name`, `description`, and `tags`.
    2.  Links the new `ServiceType` entry's `ActionHash` to the `service_types.status.pending` anchor.
  - **Access Control**: Any valid, authenticated agent.
  - **Returns**: The `Record` of the newly created `ServiceType` entry.

#### Admin-Facing Functions

(An administrator is an agent who holds a live `admin` grant; see [administration](administration.md), "The chain of grants".)

    -   **`admin_create_service_type(input: ServiceType) -> ExternResult<Record>`**
    -   **Description**: Allows an administrator to directly create and approve a `ServiceType`.
    -   **Actions**:
        1.  Creates a new `ServiceType` entry.
        2.  Links the `ServiceType`'s `ActionHash` to the `service_types.status.approved` anchor.
        3.  Links the `ServiceType`'s `ActionHash` to the appropriate technical classification anchor:
            -   `service_types.classification.technical` if `input.technical` is true
            -   `service_types.classification.non_technical` if `input.technical` is false
    -   **Access Control**: Admin only.
    -   **Returns**: The `Record` of the newly created and approved `ServiceType` entry.

- **`approve_service_type(service_type_ah: ActionHash) -> ExternResult<ActionHash>`**
  - **Description**: Allows an administrator to approve a `ServiceType` that is currently `pending` (or `rejected`).
  - **Actions**:
    1.  Validates that `service_type_ah` points to an existing `ServiceType` entry.
    2.  Removes any existing links from `service_types.status.pending` or `service_types.status.rejected` to `service_type_ah`.
    3.  Creates a link from `service_types.status.approved` to `service_type_ah`.
    4.  Fetches the `ServiceType` entry to get its technical classification.
    5.  Links `service_type_ah` from the appropriate technical classification anchor:
        - `service_types.classification.technical` if `technical` is true
        - `service_types.classification.non_technical` if `technical` is false
  - **Access Control**: Admin only.
  - **Returns**: The `ActionHash` of the approved `ServiceType`.

- **`reject_service_type(service_type_ah: ActionHash, reason: Option<String>) -> ExternResult<ActionHash>`**
  - **Description**: Allows an administrator to reject a `ServiceType` (whether `pending` or `approved`).
  - `reason` is optional and currently not stored directly on DHT, but could be logged or emitted as a signal.
  - **Actions**:
    1.  Validates `service_type_ah`.
    2.  Removes links from `service_types.status.pending` or `service_types.status.approved` to `service_type_ah`.
    3.  Creates a link from `service_types.status.rejected` to `service_type_ah`.
    4.  If the `ServiceType` was previously approved:
        - Fetches the `ServiceType` entry to get its technical classification.
        - Removes links from appropriate technical classification anchors to `service_type_ah`.
        - **Crucially**: Triggers cross-zome calls or signals to `requests_coordinator` and `offers_coordinator` to handle cleanup of links from existing `Request` and `Offer` entries that referenced this `service_type_ah`. (Requires granted capabilities).
  - **Access Control**: Admin only.
  - **Returns**: The `ActionHash` of the rejected `ServiceType`.

- **`admin_update_service_type(original_action_hash: ActionHash, updated_input: ServiceType) -> ExternResult<Record>`**
  - **Description**: Allows an administrator to update an existing `ServiceType`.
  - **Actions**:
    1.  Creates an update for the `ServiceType` entry pointed to by `original_action_hash`.
    2.  The status of the `ServiceType` (e.g., `approved`) is generally maintained unless explicitly changed by a separate call to `approve_service_type` or `reject_service_type`.
    3.  If the `ServiceType` is `approved` and technical classification has changed:
        - Removes links from the old technical classification anchor.
        - Adds links to the new technical classification anchor based on `updated_input.technical`.
  - **Access Control**: Admin only.
  - **Returns**: The `Record` of the updated `ServiceType` entry (new ActionHash, same EntryHash).

- **`admin_delete_service_type(original_action_hash: ActionHash) -> ExternResult<ActionHash>`**
  - **Description**: Allows an administrator to delete a `ServiceType` entry.
  - **Actions**:
    1.  Creates a delete action for the entry identified by `original_action_hash`.
    2.  Removes all links from status anchors (`pending`, `approved`, `rejected`) to this `ServiceType`'s ActionHash(es).
    3.  If the `ServiceType` was `approved`:
        - Removes all links from technical classification anchors.
        - Triggers cross-zome calls/signals for `Request`/`Offer` link cleanup if it was `approved`.
  - **Access Control**: Admin only.
  - **Returns**: The `ActionHash` of the delete action.

#### Getter Functions

- **`get_service_type(service_type_ah: ActionHash) -> ExternResult<Option<Record>>`**
  - **Description**: Retrieves a specific `ServiceType` entry by its `ActionHash`.
  - **Access Control**: Public.
  - **Returns**: `Some(Record)` if found, `None` otherwise.

- **`get_latest_service_type_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>>`**
  - **Description**: Retrieves the latest revision of a service type that counts (see `ServiceTypeUpdates`). A revision's hash is accepted too: the read resolves it to the chain root first (#229).
  - **Access Control**: Public.
  - **Returns**: The latest `Record`, or `None` if not found.

- **`get_pending_service_types() -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all `ServiceType` entries currently linked to the `service_types.status.pending` anchor.
  - **Access Control**: Admin only.
  - **Returns**: A vector of `Record`s.

  - **`get_approved_service_types() -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all `ServiceType` entries currently linked to the `service_types.status.approved` anchor.
  - **Access Control**: Public (essential for UI selectors, general browsing).
  - **Returns**: A vector of `Record`s.

  - **`get_rejected_service_types() -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all `ServiceType` entries currently linked to the `service_types.status.rejected` anchor.
  - **Access Control**: Admin only.
  - **Returns**: A vector of `Record`s.

  - **`get_all_service_types_admin() -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all `ServiceType` entries regardless of status (combines pending, approved, rejected, or fetches all known entries).
  - **Access Control**: Admin only.
  - **Returns**: A vector of `Record`s.

#### Technical Classification Functions

- **`get_technical_service_types() -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all _approved_ `ServiceType` entries that are classified as technical.
  - **Access Control**: Public.
  - **Returns**: A vector of `Record`s.

- **`get_non_technical_service_types() -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all _approved_ `ServiceType` entries that are classified as non-technical.
  - **Access Control**: Public.
  - **Returns**: A vector of `Record`s.

- **`get_service_types_by_classification(technical: bool) -> ExternResult<Vec<Record>>`**
  - **Description**: Retrieves all _approved_ `ServiceType` entries filtered by technical classification.
  - **Access Control**: Public.
  - **Returns**: A vector of `Record`s.

- **`get_classification_statistics() -> ExternResult<(u32, u32)>`**
  - **Description**: Returns count statistics for technical vs non-technical service types.
  - **Access Control**: Public.
  - **Returns**: A tuple containing (technical_count, non_technical_count).

**REMOVED FUNCTIONS :**

- ~~`get_service_types_by_tag`~~ - Tags functionality completely removed
- ~~`get_service_types_by_tags`~~ - Tags functionality completely removed
- ~~`search_service_types_by_tag_prefix`~~ - Tags functionality completely removed
- ~~`get_tag_statistics`~~ - Tags functionality completely removed
- ~~`get_all_service_type_tags`~~ - Tags functionality completely removed

#### Cross-Entity Discovery Functions

- **`get_requests_by_classification(technical: bool) -> ExternResult<Vec<Record>>`** (NEW)
  - **Description**: Discovers requests associated with service types that match the technical classification.
  - **Implementation**: Calls `get_service_types_by_classification` then finds all requests linked to those service types.
  - **Access Control**: Public.
  - **Returns**: A vector of Request `Record`s.

- **`get_offers_by_classification(technical: bool) -> ExternResult<Vec<Record>>`** (NEW)
  - **Description**: Discovers offers associated with service types that match the technical classification.
  - **Implementation**: Calls `get_service_types_by_classification` then finds all offers linked to those service types.
  - **Access Control**: Public.
  - **Returns**: A vector of Offer `Record`s.

**REMOVED FUNCTIONS :**

- ~~`get_requests_by_tag`~~ - Tags functionality completely removed
- ~~`get_offers_by_tag`~~ - Tags functionality completely removed

#### Retirement

- **`get_listings_naming_retired_service_types() -> ExternResult<Vec<RetiredItemListings>>`**
  - **Description**: Each retired service type, when it was retired, and the active listings that still name it, by their originals (`utils::listings::RetiredItemListings`). Administrators and stewards review these: authors are told on the listing, and are given `RETIREMENT_GRACE_DAYS` (14) to archive it before it may be removed, though an administrator may remove one earlier, with a reason. A listing whose service type is retired takes no new proposals or counters (`ExchangeError::ServiceTypeRetired`); open exchanges finish as they are.
  - **Access Control**: Public.
- **In the interface**: a listing's author sees a "Retired" notice on the listing and in My Listings, saying it takes no new proposals and asking them to archive it within the 14 days; administrators and stewards review the listings, with when each grace period ends, at Admin, Retired items (`/admin/retired-listings`), and remove one there with a reason. The same holds for a retired medium of exchange.
- **Editing a listing whose service type was retired**: `update_service_type_links` links again a service type the listing's original already names, whatever its state; only one it does not yet name must be approved. A listing's service type never changes, so an edit always keeps it.

### 3.3. Cross-Zome Interactions

- **Called by `requests_coordinator` and `offers_coordinator`:**
  - To validate that `ServiceType` ActionHashes provided during `Request`/`Offer` creation/update correspond to _approved_ `ServiceType`s. This is typically done by calling `get_service_type` and then checking its linkage to the `service_types.status.approved` anchor, or by ensuring the `ActionHash` is part of the list returned by `get_approved_service_types`.

- **Calls to `requests_coordinator` and `offers_coordinator`:**
  - None to clean up links: rejecting or retiring a service type leaves the links from the listings that name it (#234).
  - Tag-based discovery functions coordinate with both coordinators to provide cross-entity discovery.

## 4. Testing Status

### Backend Tests (Sweettest)

- ✅ Service type CRUD operations and status management
- ✅ Technical classification filtering and indexing
- ✅ Classification statistics and counting
- ✅ Cross-entity discovery by technical classification
- ✅ Admin workflow (suggest, approve, reject)
- ✅ Permission validation and access control

### Frontend Integration

- ✅ **Effect-TS Service Layer**: Complete with all zome functions exposed
- ✅ **Reactive Svelte Store**: Full state management with caching and event bus
- ✅ **UI Components**: Complete table layout implementation (ServiceTypesTable.svelte)
- ✅ **Technical Classification**: Filter and sort controls for technical vs non-technical
- ✅ **Admin Interface**: Table-based management replacing card layout
- ✅ **Cross-Store Integration**: Requests and offers stores enhanced with classification-based discovery
- ✅ **Test Coverage**: All unit tests passing (part of 343 total test suite across 20 files)

## 5. Implementation Notes

### Performance Considerations

- Path anchor indexing provides efficient classification-based queries
- Table layout improves data density and scanning ability
- Caching implemented at service and store levels
- Lazy loading and pagination patterns available for large datasets

### Data Integrity

- Only approved service types can be linked to requests/offers
- Technical classification cleanup on service type deletion/rejection
- Cross-zome validation ensures consistency

### User Experience

- **Table Layout**: Improved data density and administrative efficiency
- **Technical Classification**: Clear filtering between technical and non-technical services
- **Responsive Design**: Table works correctly on mobile devices
- **Intuitive Admin Workflow**: Streamlined service type moderation interface
- **Performance**: Maintained good performance with table display
- **Accessibility**: Standards maintained in new table implementation

### UI/UX Improvements

- **Card to Table Conversion**: Enhanced administrative interface with better data scanning
- **Filter/Sort Controls**: Technical classification filtering for better organization
- **Mobile Responsiveness**: Table adapts correctly to different screen sizes
- **Action Integration**: Edit, delete, and view actions seamlessly integrated into table
