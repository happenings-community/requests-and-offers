# Frontend Composables API

Composables sit between components and stores: they hold a screen's own state and logic, in `ui/src/lib/composables/`.

## Composables

### `composables/domain/exchanges/`

| Composable | For |
|---|---|
| `useCounterProposal` | a counter-proposal to an agreement |
| `useExchangeDetails` | one exchange: its state, whose move it is, and what a party can do |
| `useExchangesManagement` | the My Exchanges list, its tabs and filters |
| `useListingInterest` | interest registered on one listing |

### `composables/domain/hrea/`

| Composable | For |
|---|---|
| `useHreaDashboard` | the admin hREA dashboard |
| `useListingSources` | the listing an hREA proposal mirrors |
| `useMediumRoots` | the original hash of each medium of exchange |

### `composables/domain/messaging/`

| Composable | For |
|---|---|
| `useConversation` | one conversation |
| `useMessages` | the Messages list |
| `useMessagingWhileSignedIn` | the background reads and retries of messaging |

### `composables/domain/offers/`

| Composable | For |
|---|---|
| `useOffersManagement` | offers |

### `composables/domain/organizations/`

| Composable | For |
|---|---|
| `useCoordinatorNames` | the coordinator names of a list of organisations |
| `useOrganizationsManagement` | organisations |

### `composables/domain/requests/`

| Composable | For |
|---|---|
| `useRequestsManagement` | requests |

### `composables/domain/service-types/`

| Composable | For |
|---|---|
| `useServiceTypeDetails` | one service type |
| `useServiceTypeFormManagement` | the service type form |
| `useServiceTypesManagement` | service types |

### `composables/domain/users/`

| Composable | For |
|---|---|
| `useApplicationStages` | the stage of each pending application |
| `useApprovalWatch` | a pending member's own status |
| `useUsersManagement` | users |

### `composables/search/`

| Composable | For |
|---|---|
| `useOfferSearch` | search over offers |
| `useOrganizationSearch` | search over organisations |
| `useRequestSearch` | search over requests |
| `useServiceTypeSearch` | search over service types |
| `useServiceTypeSorting` | sorting of service types |
| `useUserSearch` | search over users |

### `composables/ui/`

| Composable | For |
|---|---|
| `useEffectTask` | runs an Effect task and keeps its outcome |
| `useErrorBoundary` | [error boundary](./errors.md#error-boundary) |
| `usePrerequisitesGuard` | whether service types and mediums of exchange exist |
| `useUserAccessGuard` | the user's access |

### `composables/connection/`

| Composable | For |
|---|---|
| `useAdminStatusGuard` | keeps administrator status up to date |
| `useBackgroundAdminCheck` | administrator check in the background |
| `useConnectionGuard` | an Effect that waits for the Holochain connection |

## Service Type Sorting

`useServiceTypeSorting(initialField = 'name', initialDirection = 'asc')` sorts a list of service types.

```typescript
// Sorting criteria
export type ServiceTypeSortField = 'name' | 'type' | 'created_at' | 'updated_at';
export type ServiceTypeSortDirection = 'asc' | 'desc';

export interface ServiceTypeSortState {
  field: ServiceTypeSortField;
  direction: ServiceTypeSortDirection;
}

export interface ServiceTypeSortReturn {
  sortState: ServiceTypeSortState;
  sortServiceTypes: (serviceTypes: UIServiceType[]) => UIServiceType[];
  updateSort: (field: ServiceTypeSortField, direction?: ServiceTypeSortDirection) => void;
  toggleSort: (field: ServiceTypeSortField) => void;
  getSortIcon: (field: ServiceTypeSortField) => string;
  isSortedBy: (field: ServiceTypeSortField) => boolean;
}
```

Names sort A to Z ignoring case and accents, with numbers read as numbers (`byName`, same file).
Sorting by `type` puts non-technical first, then sorts by name.
