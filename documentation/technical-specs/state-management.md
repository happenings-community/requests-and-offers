# State Management Documentation

This document details the state management approach in the Requests and Offers application, which uses Svelte stores
integrated with Effect TS for robust error handling and data flow management.

## Store Architecture

The application uses a standardized store architecture located in `ui/src/lib/stores/`, with factory functions creating
Effect-integrated Svelte stores.

### Store Organization

```
ui/src/lib/stores/
├── administration.store.svelte.ts      # Administration
├── exchanges.store.svelte.ts           # Exchanges
├── hrea.store.svelte.ts                # hREA integration
├── mediums_of_exchange.store.svelte.ts # Mediums of exchange
├── messaging.store.svelte.ts           # Messaging
├── offers.store.svelte.ts              # Offers
├── organizations.store.svelte.ts       # Organizations
├── requests.store.svelte.ts            # Requests
├── serviceTypes.store.svelte.ts        # Service types
├── users.store.svelte.ts               # Users
├── weave.store.svelte.ts               # Moss (Weave) context
└── storeEvents.ts                      # Event bus
```

The members of each store are listed in the [Frontend Stores API](api/frontend/stores.md).

## Shared Helpers

Stores share the helpers of `ui/src/lib/utils/store-helpers/`: record conversion (`createUIEntityFromRecord`, `mapRecordsToUIEntities`), cache synchronisation (`createGenericCacheSyncHelper`), loading state (`withLoadingState`), errors (`createErrorHandler`), event emitters, fetchers and status transitions.
They are described in [store helpers](api/frontend/store-helpers.md).
`serviceTypes.store.svelte.ts` is the reference implementation.

## Store Factory Pattern

A factory is an Effect that takes its services from the context and returns the store object.
The messaging store is the exception: `createMessagingStore()` is a plain function.

```typescript
export const createServiceTypesStore = (): E.Effect<
  ServiceTypesStore,
  never,
  HolochainClientServiceTag | ServiceTypesServiceTag | CacheServiceTag
> =>
  E.gen(function* () {
    const serviceTypesService = yield* ServiceTypesServiceTag;
    const cacheService = yield* CacheServiceTag;

    const serviceTypes: UIServiceType[] = $state([]);
    let loading: boolean = $state(false);
    let error: string | null = $state(null);
    // helpers, operations and the returned object
  });
```

The module then provides the layers and exports one instance:

```typescript
const serviceTypesStore: ServiceTypesStore = pipe(
  createServiceTypesStore(),
  E.provide(CacheServiceLive),
  E.provide(ServiceTypesServiceLive),
  E.provide(HolochainClientServiceLive),
  E.runSync
);

export default serviceTypesStore;
```

## Cross-Store Communication

Stores publish and subscribe on `storeEventBus`: see the [Event Bus Pattern](event-bus-pattern.md).

## Data Flow

The application follows a unidirectional data flow pattern:

1. **User Interaction**: Component triggers an action via store method
2. **Store Processing**: Store calls appropriate service method using Effect TS
3. **Service Execution**: Service communicates with Holochain backend
4. **Data Return**: Results flow back through service to store
5. **State Update**: Store updates its state using Svelte 5 reactivity
6. **UI Update**: Components reactively update based on store state changes
7. **Cross-Store Updates**: Event bus notifies other stores of relevant changes

## Best Practices

1. **Always use Effect for async operations**: Avoid mixing Promises and Effects
2. **Implement proper error handling**: Use tagged errors with context
3. **Maintain store isolation**: Use event bus for cross-store communication
4. **Use the shared helpers**: For consistent implementation
5. **Add proper type definitions**: For all store state and methods
6. **Document store interfaces**: For developer reference
7. **Add comprehensive tests**: For store functionality
