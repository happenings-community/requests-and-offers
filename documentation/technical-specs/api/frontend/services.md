# Frontend Services API

The Effect-TS services that call the zomes, one per domain, in `ui/src/lib/services/`.
Each section lists the members of the service interface; the signatures are in the source file.

## Service Architecture

Each domain service is an interface, a `Context.Tag` class and a `Layer` that depends on `HolochainClientServiceTag`.
Zome calls go through `wrapZomeCallWithErrorFactory` (`ui/src/lib/utils/zome-helpers.ts`), which turns the client's promise into an Effect that fails with the domain's tagged error.
From `serviceTypes.service.ts`:

```typescript
// Helper to wrap Promise-based methods in Effect
const wrapZomeCall = <T>(
  zomeName: string,
  fnName: string,
  payload: unknown,
  context: string = SERVICE_TYPE_CONTEXTS.GET_SERVICE_TYPE
): E.Effect<T, ServiceTypeError> =>
  wrapZomeCallWithErrorFactory(
    holochainClient,
    zomeName,
    fnName,
    payload,
    context,
    ServiceTypeError.fromError
  );

const createServiceType = (serviceType: ServiceTypeInDHT): E.Effect<Record, ServiceTypeError> =>
  wrapZomeCall('service_types', 'create_service_type', {
    service_type: serviceType
  });
```

## Domain Services

### Service types

`ui/src/lib/services/zomes/serviceTypes.service.ts`: `ServiceTypesService`, tag `ServiceTypesServiceTag`, layer `ServiceTypesServiceLive`.

`createServiceType`, `getServiceType`, `getLatestServiceTypeRecord`, `updateServiceType`, `deleteServiceType`, `getAllServiceTypes`, `getRequestsForServiceType`, `getOffersForServiceType`, `getUsersForServiceType`, `getServiceTypesForEntity`, `linkToServiceType`, `unlinkFromServiceType`, `updateServiceTypeLinks`, `deleteAllServiceTypeLinksForEntity`, `suggestServiceType`, `approveServiceType`, `rejectServiceType`, `getPendingServiceTypes`, `getApprovedServiceTypes`, `getRejectedServiceTypes`, `getServiceTypeStatus`.

### Requests

`ui/src/lib/services/zomes/requests.service.ts`: `RequestsService`, tag `RequestsServiceTag`, layer `RequestsServiceLive`.

`createRequest`, `getLatestRequestRecord`, `getRequestRecord`, `getLatestRequest`, `updateRequest`, `getActiveRequestsRecords`, `getArchivedRequestsRecords`, `getUserRequestsRecords`, `getUserActiveRequestsRecords`, `getUserArchivedRequestsRecords`, `getOrganizationRequestsRecords`, `deleteRequest`, `archiveRequest`, `getMyListings`, `getServiceTypesForRequest`, `getMediumsOfExchangeForRequest`, `getRequestOrganization`.

### Offers

`ui/src/lib/services/zomes/offers.service.ts`: `OffersService`, tag `OffersServiceTag`, layer `OffersServiceLive`.

`createOffer`, `getLatestOfferRecord`, `getOfferRecord`, `getLatestOffer`, `updateOffer`, `getActiveOffersRecords`, `getArchivedOffersRecords`, `getUserOffersRecords`, `getUserActiveOffersRecords`, `getUserArchivedOffersRecords`, `getOrganizationOffersRecords`, `getOfferCreator`, `getOfferOrganization`, `deleteOffer`, `archiveOffer`, `getMyListings`, `getMediumsOfExchangeForOffer`, `getServiceTypesForOffer`.

### Users

`ui/src/lib/services/zomes/users.service.ts`: `UsersService`, tag `UsersServiceTag`, layer `UsersServiceLive`.

`createUser`, `getLatestUserRecord`, `getUserStatusLink`, `getUserAgents`, `updateUser`, `getAcceptedUsersLinks`, `getAgentUser`, `canClaimFirstAdministrator`, `claimFirstAdministrator`.

### Organizations

`ui/src/lib/services/zomes/organizations.service.ts`: `OrganizationsService`, tag `OrganizationsServiceTag`, layer `OrganizationsServiceLive`.

`createOrganization`, `getLatestOrganizationRecord`, `getAllOrganizationsLinks`, `getOrganizationStatusLink`, `getOrganizationMembersLinks`, `getOrganizationCoordinatorsLinks`, `addOrganizationMember`, `removeOrganizationMember`, `addOrganizationCoordinator`, `removeOrganizationCoordinator`, `getUserOrganizationsLinks`, `getAcceptedOrganizationsLinks`, `updateOrganization`, `deleteOrganization`, `leaveOrganization`, `isOrganizationCoordinator`, `getOrganizationContactsLinks`, `setOrganizationContact`, `removeOrganizationContact`.

### Administration

`ui/src/lib/services/zomes/administration.service.ts`: `AdministrationService`, tag `AdministrationServiceTag`, layer `AdministrationServiceLive`.

`isProgenitor`, `getAllUsersLinks`, `getAllOrganizationsLinks`, `registerAdministrator`, `addAdministrator`, `removeAdministrator`, `getAllAdministratorsLinks`, `createStatus`, `getLatestStatusRecord`, `registerNetworkAdministrator`, `checkIfAgentIsAdministrator`, `getAllRevisionsForStatus`, `updateEntityStatus`, `getLatestStatusRecordForEntity`, `getAcceptedEntities`.

### Exchanges

`ui/src/lib/services/zomes/exchanges.service.ts`: `ExchangesService`, tag `ExchangesServiceTag`, layer `ExchangesServiceLive`.

`createInterest`, `withdrawInterest`, `getInterestsForListing`, `getMyInterests`, `createAgreement`, `respondToAgreement`, `counterAgreement`, `completeAgreement`, `reviewAgreement`, `cancelAgreement`, `getExchange`, `getMyExchanges`, `getExchangesForListing`.

### Mediums of exchange

`ui/src/lib/services/zomes/mediums-of-exchange.service.ts`: `MediumsOfExchangeService`, tag `MediumsOfExchangeServiceTag`, layer `MediumsOfExchangeServiceLive`.

`suggestMediumOfExchange`, `createMediumOfExchange`, `getMediumOfExchange`, `getLatestMediumOfExchangeRecord`, `resolveToOriginal`, `getAllMediumsOfExchange`, `getPendingMediumsOfExchange`, `getApprovedMediumsOfExchange`, `getRejectedMediumsOfExchange`, `approveMediumOfExchange`, `rejectMediumOfExchange`, `getMediumsOfExchangeForEntity`, `updateMediumOfExchange`, `deleteMediumOfExchange`.

### Messaging

`ui/src/lib/services/zomes/messaging.service.ts`: `MessagingService`, tag `MessagingServiceTag`, layer `MessagingServiceLive`.

`sendMessage`, `sendRoleMessage`, `getInbox`, `getInboxDelta`, `getMessage`, `getSent`, `findSent`, `sendReceipt`, `getRoleInbox`, `getMyRoleCorrespondence`.

## Base Services

### Holochain Client Service

`ui/src/lib/services/HolochainClientService.svelte.ts`: `HolochainClientService`, tag `HolochainClientServiceTag`, layer `HolochainClientServiceLive`.
Its methods return promises, not Effects.

`appId`, `client`, `isConnected`, `isConnecting`, `connectClient`, `waitForConnection`, `getAppInfo`, `getPeerMetaInfo`, `getNetworkPeerStatus`, `callZome`, `onZomeSignal`, `verifyConnection`, `getNetworkSeed`, `getNetworkInfo`, `getNetworkPeers`.

#### Network information

`getNetworkInfo(roleName?: RoleName): Promise<NetworkInfo>` calls the `misc` zome's `get_network_info` for the role (default `requests_and_offers`).

```typescript
export interface NetworkInfo {
  networkSeed: string;
  dnaHash: string;
  roleName: string;
  integrityZomeNames?: string[];
}
```

`integrityZomeNames` lists the DNA's integrity zomes, which says which optional modules this network was created with. It is optional because a DNA built before the field existed returns without it. **A missing list means not known**, never that a module is absent: code that checks for a module must treat `undefined` as unknown and keep its present-mode behaviour until the list has been read.

### hREA Service

`ui/src/lib/services/hrea.service.ts`: `HreaService`, tag `HreaServiceTag`, layer `HreaServiceLive`.

`initialize`, `createPerson`, `updatePerson`, `createOrganization`, `updateOrganization`, `getAgent`, `getAgents`, `createResourceSpecification`, `updateResourceSpecification`, `deleteResourceSpecification`, `getResourceSpecification`, `getResourceSpecifications`, `getResourceSpecificationsByClass`, `createProposal`, `updateProposal`, `deleteProposal`, `getProposal`, `getProposals`, `getProposalsWithIntents`, `getProposalsByAgent`, `getUnits`, `createUnit`, `createAgreement`, `createCommitment`, `getLatestCommitments`, `updateCommitment`, `createEconomicEvent`, `getAgreements`, `getCommitments`, `getEconomicEvents`, `createIntent`, `updateIntent`, `deleteIntent`, `getIntent`, `getIntents`, `getIntentsByProposal`.

## Errors

Each service fails with its domain's tagged error: see [errors](./errors.md).

## Tests

Service tests are under `ui/tests/unit/services/`, with mocks under `ui/tests/mocks/`.
