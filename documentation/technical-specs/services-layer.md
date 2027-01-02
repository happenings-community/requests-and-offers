# Services Layer Documentation

The services layer handles communication with the Holochain conductor.
It is the first layer of the [7-layer pattern](../guides/domain-implementation.md): Effect-TS services with `Context.Tag` dependency injection.

## Service Organization

```
ui/src/lib/services/
├── HolochainClientService.svelte.ts     # Connection and zome calls
├── hrea.service.ts                      # hREA
└── zomes/                               # One service per domain
    ├── administration.service.ts
    ├── exchanges.service.ts
    ├── mediums-of-exchange.service.ts
    ├── messaging.service.ts
    ├── offers.service.ts
    ├── organizations.service.ts
    ├── requests.service.ts
    ├── serviceTypes.service.ts
    └── users.service.ts
```

The members of each service are listed in the [Frontend Services API](api/frontend/services.md).

## Anatomy of a Service

Taken from `serviceTypes.service.ts`, the reference domain.

### 1. Interface and tag

```typescript
export interface ServiceTypesService {
  readonly suggestServiceType: (
    serviceType: ServiceTypeInDHT
  ) => E.Effect<Record, ServiceTypeError>;
  // ...
}

export class ServiceTypesServiceTag extends Context.Tag('ServiceTypesService')<
  ServiceTypesServiceTag,
  ServiceTypesService
>() {}
```

### 2. Errors

Each domain has a `Data.TaggedError` with a `fromError` factory: see [errors](api/frontend/errors.md).

### 3. Schemas

Each domain's schemas are `Schema.Class` or `Schema.Struct` definitions: see [schemas](api/frontend/schemas.md).

### 4. Live layer

The live layer takes the client service from the context and wraps each zome call with `wrapZomeCallWithErrorFactory`.

```typescript
export const ServiceTypesServiceLive: Layer.Layer<
  ServiceTypesServiceTag,
  never,
  HolochainClientServiceTag
> = Layer.effect(
  ServiceTypesServiceTag,
  E.gen(function* () {
    const holochainClient = yield* HolochainClientServiceTag;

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

    // one method per zome function, then:
    return ServiceTypesServiceTag.of({ /* the methods */ });
  })
);
```

## Holochain Client Service

`HolochainClientService` owns the connection.
Its `callZome(zomeName, fnName, payload, capSecret?, roleName?)` returns a promise; `wrapZomeCallWithErrorFactory` turns it into an Effect, after `waitForConnection()`.

## hREA

`hrea.service.ts` talks to the hREA DNA through the `@valueflows/vf-graphql-holochain` schema and an Apollo client.

## Working with Services

### In stores

A store factory is an Effect that takes its services from the context:

```typescript
export const createServiceTypesStore = (): E.Effect<
  ServiceTypesStore,
  never,
  HolochainClientServiceTag | ServiceTypesServiceTag | CacheServiceTag
> =>
  E.gen(function* () {
    const serviceTypesService = yield* ServiceTypesServiceTag;
    const cacheService = yield* CacheServiceTag;
    // state and operations
  });
```

### In components

Components use stores and composables, not services.

### Adding a method

1. Add the signature to the service interface.
2. Implement it in the live layer.
3. Add the error context in `error-contexts.ts`.
4. Add a schema if the payload needs one.
5. Write its test under `ui/tests/unit/services/`.
6. Expose it through the store.
