# Frontend Stores API

The Svelte 5 stores in `ui/src/lib/stores/`.
A store holds reactive state (`$state`) and exposes operations over one domain.
Each section lists the members of the store type; the signatures are in the source file.

## Store Architecture

Except for messaging, whose factory is a plain function, each factory returns an Effect that builds the store, and needs its service tags provided.
The service types store, for instance:

```typescript
const serviceTypesStore: ServiceTypesStore = pipe(
  createServiceTypesStore(),
  E.provide(CacheServiceLive),
  E.provide(ServiceTypesServiceLive),
  E.provide(HolochainClientServiceLive),
  E.runSync
);
```

The shared helpers are described in [store helpers](./store-helpers.md), and the events stores send each other in [events](./events.md).

## Domain Stores

### Service types

`ui/src/lib/stores/serviceTypes.store.svelte.ts`: `ServiceTypesStore`, built by `createServiceTypesStore()`.

`serviceTypes`, `pendingServiceTypes`, `approvedServiceTypes`, `rejectedServiceTypes`, `loading`, `error`, `cache`, `getServiceType`, `getAllServiceTypes`, `createServiceType`, `updateServiceType`, `deleteServiceType`, `hasServiceTypes`, `getServiceTypesForEntity`, `invalidateCache`, `suggestServiceType`, `approveServiceType`, `rejectServiceType`, `getPendingServiceTypes`, `getApprovedServiceTypes`, `getRejectedServiceTypes`.

### Requests

`ui/src/lib/stores/requests.store.svelte.ts`: `RequestsStore`, built by `createRequestsStore()`.

`requests`, `activeRequests`, `archivedRequests`, `loading`, `error`, `cache`, `searchResults`, `getRequest`, `getActiveRequests`, `getArchivedRequests`, `createRequest`, `updateRequest`, `deleteRequest`, `archiveRequest`, `getMyListings`, `hasActiveRequests`, `getUserRequests`, `getUserActiveRequests`, `getUserArchivedRequests`, `getOrganizationRequests`, `getLatestRequest`, `invalidateCache`.

### Offers

`ui/src/lib/stores/offers.store.svelte.ts`: `OffersStore`, built by `createOffersStore()`.

`offers`, `activeOffers`, `archivedOffers`, `loading`, `error`, `cache`, `getOffer`, `getListingType`, `getLatestOffer`, `getActiveOffers`, `getArchivedOffers`, `getUserOffers`, `getUserActiveOffers`, `getUserArchivedOffers`, `getOrganizationOffers`, `createOffer`, `updateOffer`, `deleteOffer`, `archiveOffer`, `getMyListings`, `hasActiveOffers`, `invalidateCache`.

### Users

`ui/src/lib/stores/users.store.svelte.ts`: `UsersStore`, built by `createUsersStore()`.

`currentUser`, `acceptedUsers`, `loading`, `error`, `cache`, `createUser`, `firstAdministratorClaimRefused`, `getLatestUser`, `getUserByActionHash`, `setCurrentUser`, `refreshCurrentUser`, `canClaimFirstAdministrator`, `updateCurrentUser`, `getAcceptedUsers`, `getUserStatusLink`, `getUsersByActionHashes`, `refresh`, `getUserAgents`, `getUserByAgentPubKey`, `getNetworkPeers`, `invalidateCache`.

### Organizations

`ui/src/lib/stores/organizations.store.svelte.ts`: `OrganizationsStore`, built by `createOrganizationsStore()`.

`acceptedOrganizations`, `currentOrganization`, `currentMembers`, `currentCoordinators`, `currentContact`, `loading`, `error`, `cache`, `createOrganization`, `getLatestOrganization`, `getOrganizationByActionHash`, `setCurrentOrganization`, `getAcceptedOrganizations`, `addMember`, `removeMember`, `addCoordinator`, `removeCoordinator`, `updateOrganization`, `deleteOrganization`, `leaveOrganization`, `isOrganizationCoordinator`, `getUserOrganizations`, `setContact`, `removeContact`, `invalidateCache`.

### Administration

`ui/src/lib/stores/administration.store.svelte.ts`: `AdministrationStore`, built by `createAdministrationStore()`.

`allUsers`, `allOrganizations`, `administrators`, `nonAdministrators`, `allUsersStatusesHistory`, `allOrganizationsStatusesHistory`, `agentIsAdministrator`, `isProgenitor`, `loading`, `error`, `cache`, `initialize`, `forceRefresh`, `fetchAllUsers`, `fetchAllOrganizations`, `fetchAllUsersStatusHistory`, `fetchAllOrganizationsStatusHistory`, `registerNetworkAdministrator`, `addNetworkAdministrator`, `removeNetworkAdministrator`, `checkIfAgentIsAdministrator`, `getAllNetworkAdministrators`, `createStatus`, `getLatestStatusForEntity`, `updateUserStatus`, `updateOrganizationStatus`, `approveUser`, `rejectUser`, `suspendUser`, `unsuspendUser`, `approveOrganization`, `rejectOrganization`, `suspendOrganization`, `unsuspendOrganization`, `refreshAll`, `refreshLists`, `invalidateCache`, `getAllRevisionsForStatus`, `getEntityStatusHistory`, `hasAnyAdministrators`.

### Exchanges

`ui/src/lib/stores/exchanges.store.svelte.ts`: `ExchangesStore`, built by `createExchangesStore()`.

`exchanges`, `loading`, `error`, `loadMyExchanges`, `refreshMyExchanges`, `getExchange`, `getExchangesForListing`, `getInterestsForListing`, `getMyInterests`, `createInterest`, `withdrawInterest`, `createAgreement`, `respond`, `counter`, `complete`, `review`, `cancel`.

### Mediums of exchange

`ui/src/lib/stores/mediums_of_exchange.store.svelte.ts`: `MediumsOfExchangeStore`, built by `createMediumsOfExchangeStore()`.

`mediumsOfExchange`, `pendingMediumsOfExchange`, `approvedMediumsOfExchange`, `rejectedMediumsOfExchange`, `loading`, `error`, `cache`, `getMediumOfExchange`, `getLatestMediumOfExchangeRecord`, `getAllMediumsOfExchange`, `suggestMediumOfExchange`, `createMediumOfExchange`, `getPendingMediumsOfExchange`, `getApprovedMediumsOfExchange`, `resolveToOriginal`, `getRejectedMediumsOfExchange`, `approveMediumOfExchange`, `rejectMediumOfExchange`, `getAllMediumsOfExchangeByStatus`, `updateMediumOfExchange`, `deleteMediumOfExchange`, `invalidateCache`.

### Messaging

`ui/src/lib/stores/messaging.store.svelte.ts`: `MessagingStore`, built by `createMessagingStore()`.

`threads`, `faults`, `outbox`, `loading`, `everLoaded`, `error`, `loadConversations`, `threadFor`, `send`, `markThreadRead`, `receiveReceipt`, `theirReadUpTo`, `receiptsOn`, `receiptSettingFor`, `receiptsOverall`, `noticeSeen`, `markNoticeSeen`, `setReceiptsOverall`, `setReceiptsForChat`, `setArchived`, `setBlocked`, `isBlocked`, `blockedUsers`, `blockHistory`, `flushOutbox`, `startRetrying`, `listen`, `retryUnsent`, `keepRefused`, `discardUnsent`.

### hREA

`ui/src/lib/stores/hrea.store.svelte.ts`: `HreaStore`, built by `createHreaStore()`.

`userAgentMappings`, `agreementMappings`, `organizationAgentMappings`, `serviceTypeResourceSpecMappings`, `mediumOfExchangeResourceSpecMappings`, `requestProposalMappings`, `offerProposalMappings`, `agents`, `resourceSpecifications`, `proposals`, `intents`, `loading`, `error`, `apolloClient`, `initialize`, `initializeWithRetry`, `createPersonFromUser`, `updatePersonAgent`, `createOrganizationFromOrg`, `updateOrganizationAgent`, `createResourceSpecificationFromServiceType`, `updateResourceSpecification`, `deleteResourceSpecificationForServiceType`, `createResourceSpecificationFromMediumOfExchange`, `deleteResourceSpecificationForMediumOfExchange`, `getAllAgents`, `getAllResourceSpecifications`, `createRetroactiveMappings`, `createRetroactiveResourceSpecMappings`, `createRetroactiveMediumOfExchangeResourceSpecMappings`, `syncUserToAgent`, `syncOrganizationToAgent`, `syncServiceTypeToResourceSpec`, `syncMediumOfExchangeToResourceSpec`, `findAgentByActionHash`, `findResourceSpecByActionHash`, `getServiceTypeResourceSpecs`, `getMediumOfExchangeResourceSpecs`, `createProposalFromRequest`, `createProposalFromOffer`, `createAgreementFromExchange`, `recordCompletionEvent`, `loadAuditSnapshot`, `mirrorCancellation`, `deleteProposalForRequest`, `deleteProposalForOffer`, `handleRequestUpdatedEffect`, `handleOfferUpdatedEffect`, `createRetroactiveProposalMappings`, `getAllProposals`, `getAllIntents`, `findProposalByActionHash`, `dispose`.

## Tests

Store tests are under `ui/tests/unit/stores/`.
`serviceTypes.store.svelte.ts` is the reference implementation of the store helpers.
