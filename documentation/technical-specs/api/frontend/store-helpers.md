# Store-Helpers Utilities API

Comprehensive utilities for standardizing store implementations in the Requests & Offers application using Effect-TS and Svelte 5 Runes.

## Overview

The store-helpers provide a collection of reusable utilities organized into 5 modules to ensure consistency, performance, and maintainability across all domain stores.

## Module Structure

### Core Module (`core.ts`)

- **Loading state management**: `withLoadingState`, `createLoadingStateSetter`
- **Error handling**: `createErrorHandler`, `createGenericErrorHandler`
- **Operation wrapping**: Safe operation execution with connection fallback
- **Validation**: Field and hash validation utilities

### Cache Module (`cache-helpers.ts`)

- **Cache synchronization**: `createGenericCacheSyncHelper`
- **Status transitions**: `createStatusTransitionHelper`
- **Collection processing**: `processMultipleRecordCollections`
- **Batch operations**: Efficient batch cache updates
- **Cache lookup**: `createCacheLookupFunction`

### Event Module (`event-helpers.ts`)

- **Standard emitters**: `createStandardEventEmitters`
- **Status-aware emitters**: `createStatusAwareEventEmitters`
- **Domain-specific emitters**: Specialized emitters for each domain
- **Cross-domain communication**: Event bridging between domains
- **Batch and conditional emitters**: Advanced event patterns

### Record Module (`record-helpers.ts`)

- **Entity creation**: `createUIEntityFromRecord`
- **Record mapping**: `mapRecordsToUIEntities`
- **Entity factories**: Higher-order entity creation functions
- **Batch processing**: Efficient bulk record processing
- **Validation**: Record structure validation

### Fetching Module (`fetching-helpers.ts`)

- **Basic fetching**: `createEntityFetcher`
- **Cache integration**: `createCacheIntegratedFetcher`
- **Specialized fetchers**: Status-aware, paginated, filtered fetchers
- **Dependency management**: Fetchers with dependency resolution
- **Fallback strategies**: Robust fetching with error recovery

### Write Guard (`write-guard.ts`)

- **`createWriteGuard`**: keeps a background re-read from undoing a local write. A poll that replaces a list notes the write count as it starts (`begin()`), and its answer is applied only if nothing was written meanwhile; every local write to the list calls `wrote()`. #340's rule for any list; the Admin menu's minute refresh of members and organisations uses it (#411), held by `ui/tests/unit/stores/administration.store.write-guard.test.ts`.

## API Reference

In the examples, a name that the helpers do not export (`serviceOperation`, `domainService`, `newEntity`, the arrays) is an illustration.

### Core Utilities

#### `withLoadingState(operation)(setters)`

Wraps an operation with loading state management.

- `operation`: a function returning an Effect.
- `setters`: a `LoadingStateSetter`, `{ setLoading, setError }`.

It returns the operation's Effect, which sets `loading` for its duration and records the error message on failure.

```typescript
const load = withLoadingState(() => pipe(serviceOperation(), E.map(process)));

yield* load(setters);
```

#### `createErrorHandler<TError>(errorFactory, context): (error: unknown) => Effect<never, TError>`

Creates standardized error handlers with contextual information.

**Parameters:**

- `errorFactory`: Function to create domain-specific errors (e.g., `ServiceError.fromError`)
- `context`: Context string for error messages

**Returns:** Error handler function for use in Effect chains

**Example:**

```typescript
const handleError = createErrorHandler(
  ServiceTypeError.fromError,
  SERVICE_TYPE_CONTEXTS.GET_ALL_SERVICE_TYPES,
);

pipe(serviceOperation(), E.catchAll(handleError));
```

#### `createLoadingStateSetter(loadingState, errorState): LoadingStateSetter`

Creates a `LoadingStateSetter` from the loading and error state.

**Parameters:**

- `loadingState`: `{ value: boolean }`
- `errorState`: `{ value: string | null }`

The types also accept getters, but a setter built on a getter only logs a warning and changes nothing.
A store whose state is a plain `$state` variable writes its `LoadingStateSetter` by hand, as the service types store does.

**Returns:** Object with `setLoading` and `setError` methods

### Cache Utilities

#### `createGenericCacheSyncHelper<TEntity>(entityArrays): CacheSyncHelper<TEntity>`

Synchronizes cache with reactive state arrays for CRUD operations.

**Parameters:**

- `arrays`: Object containing reactive arrays (all, pending, approved, rejected)

**Returns:** Object with `syncCacheToState` function

**Example:**

```typescript
const { syncCacheToState } = createGenericCacheSyncHelper({
  all: entities,
  pending: pendingEntities,
  approved: approvedEntities,
  rejected: rejectedEntities,
});

// `newEntity` and the arrays are illustrations
// Add entity to appropriate arrays based on status
syncCacheToState(newEntity, "add");

// Update entity in all relevant arrays
syncCacheToState(updatedEntity, "update");

// Remove entity from all arrays
syncCacheToState(deletedEntity, "remove");
```

#### `createStatusTransitionHelper<T>(statusArrays, cache): { transitionEntityStatus: Function }`

Moves an entity out of the pending array into the array of its new status, and updates the cache.
An entity that is not pending is left alone: the call logs a warning and returns `null`.

**Parameters:**

- `statusArrays`: Object with pending, approved, rejected arrays
- `cache`: Cache instance for synchronization

**Returns:** Object with `transitionEntityStatus` function

**Example:**

```typescript
// `cache` and the arrays are the store's own
const { transitionEntityStatus } = createStatusTransitionHelper(
  {
    pending: pendingEntities,
    approved: approvedEntities,
    rejected: rejectedEntities,
  },
  cache,
);

// Move entity from pending to approved
transitionEntityStatus(entityHash, "approved");
```

#### `processMultipleRecordCollections<TRecord, TEntity>(config, collections): Record<string, TEntity[]>`

Processes complex API responses with multiple record collections.

**Parameters:**

- `config`: Configuration object with converter, cache, and target arrays
- `collections`: the records, keyed by status

**Returns:** The entities, keyed by the same statuses. The target arrays are emptied first, then filled

**Example:**

```typescript
// Illustration: the converter, cache and arrays are the store's own
const entitiesByStatus = processMultipleRecordCollections(
  {
    converter: createUIEntity,
    cache,
    targetArrays: {
      all: allEntities,
      pending: pendingEntities,
      approved: approvedEntities,
      rejected: rejectedEntities
    }
  },
  { pending: [...], approved: [...], rejected: [...] }
);
```

### Event Utilities

#### `createStandardEventEmitters<TEntity>(entityName)`

Returns an `EventEmitter` with `emitCreated(entity)`, `emitUpdated(entity)` and `emitDeleted(hash)`.

```typescript
const eventEmitters = createStandardEventEmitters<UIRequest>("request");

eventEmitters.emitCreated(newRequest);
eventEmitters.emitUpdated(updatedRequest);
eventEmitters.emitDeleted(requestHash);
```

#### `createStatusAwareEventEmitters<TEntity>(entityName)`

Adds `emitStatusChanged(entity)`, which emits `{entityName}:status:changed` and, when the entity has a `status`, `{entityName}:{status}`.

```typescript
const eventEmitters =
  createStatusAwareEventEmitters<UIServiceType>("serviceType");

eventEmitters.emitCreated(serviceType);
eventEmitters.emitStatusChanged?.(serviceType);
```

See [events](./events.md) for the event names.

### Record Utilities

#### `createUIEntityFromRecord<TEntry, TEntity>(entityMapper)`

Builds a converter from a Holochain record to a UI entity.

- `entityMapper`: `(entry, actionHash, timestamp, additionalData?) => TEntity`

It returns `(record, additionalData?) => TEntity | null`.

```typescript
const createUIServiceType = createUIEntityFromRecord<
  ServiceTypeInDHT,
  UIServiceType
>((entry, actionHash, timestamp, additionalData) => ({
  ...entry,
  original_action_hash: actionHash,
  previous_action_hash: actionHash,
  created_at: timestamp,
  status: (additionalData?.status as UIServiceType["status"]) || "pending",
}));

const entity = createUIServiceType(record, { status: "approved" });
```

#### `mapRecordsToUIEntities<T>(records: Record[], converter): T[]`

Maps arrays of Records to UI entities with null safety and error handling.

**Parameters:**

- `records`: Array of Holochain records
- `converter`: Entity creation function

**Returns:** Array of UI entities with null values filtered out

**Example:**

```typescript
const entities = mapRecordsToUIEntities(records, createUIServiceType);
// Filters out records that do not convert
```

#### `createEntityCreationHelper<TEntity>(converter)`

Wraps a converter made with `createUIEntityFromRecord`, and returns `{ createEntity, createEntities }`: one record with optional additional data, or an array of records.

### Fetching Utilities

#### `createEntityFetcher<TEntity, TError>(errorHandler)`

Returns an `EntityFetcher`: `(serviceMethod, config) => Effect<TEntity[], TError>`, where `config` is `{ targetArray, errorContext, setters }`.
It runs `serviceMethod`, fills `targetArray` and keeps the loading state.

```typescript
// `serviceOperation`, `entities`, `setters` and `handleError` are illustrations
const fetcher = createEntityFetcher<UIServiceType, ServiceTypeError>(handleError);

const load = fetcher(serviceOperation, {
  targetArray: entities,
  errorContext: SERVICE_TYPE_CONTEXTS.GET_ALL_SERVICE_TYPES,
  setters,
});
```

#### `createCacheIntegratedFetcher(serviceMethod, cacheGetter, cacheSetter, errorHandler, cacheExpiryMs?)`

A fetcher that reads the cache first and falls back to the service.
`cacheExpiryMs` defaults to five minutes.

## Usage Patterns

### Basic Store Implementation

```typescript
// Illustration: `createDomainStore`, `domainService`, `converter` and the
// `Domain*`, `Record*` and `UI*` names stand for a domain's own.
export const createDomainStore = () => {
  // 1. State initialization with Svelte 5 Runes
  let entities = $state<UIDomainEntity[]>([]);
  let loading = $state(false);
  let error = $state<string | null>(null);

  // 2. Helper initialization
  const createUIEntity = createUIEntityFromRecord<RecordType, UIType>(
    converter,
  );
  const eventEmitters = createStandardEventEmitters<UIType>("domain");
  const setters: LoadingStateSetter = {
    setLoading: (value) => {
      loading = value;
    },
    setError: (value) => {
      error = value;
    },
  };

  // 3. Operations with helpers
  const fetchAll = withLoadingState(() =>
    pipe(
      domainService.fetchRecords(),
      E.map((records) => {
        const processed = mapRecordsToUIEntities(records, createUIEntity);
        entities.splice(0, entities.length, ...processed);
        return processed;
      }),
    ),
  );

  // 4. Return store interface
  return {
    entities: () => entities,
    loading: () => loading,
    error: () => error,
    fetchAll: () => fetchAll(setters),
  };
};
```

### Store with Status Lists

A domain with moderation keeps one array per status, synchronised with `createGenericCacheSyncHelper`, filled with `processMultipleRecordCollections` and moved between with `createStatusTransitionHelper`.
`ui/src/lib/stores/serviceTypes.store.svelte.ts` is the working example.

## Best Practices

### Do's ✅

- **Use appropriate helpers**: Choose the right helper for each use case
- **Maintain consistency**: Use the same patterns across all stores
- **Handle errors gracefully**: Always use error handlers for Effect operations
- **Cache synchronization**: Keep cache and state synchronized
- **Event emission**: Emit events for cross-domain communication

### Don'ts ❌

- **Mix patterns**: Don't mix old patterns with new helpers
- **Skip error handling**: Always handle errors with appropriate helpers
- **Direct state mutation**: Use helpers for all state updates
- **Cache inconsistency**: Never allow cache and state to diverge
- **Silent failures**: Always provide feedback for failed operations

## Migration Guide

### From Legacy Patterns

1. **Replace manual loading state**: Use `withLoadingState` wrapper
2. **Replace manual cache sync**: Use `createGenericCacheSyncHelper`
3. **Replace manual event emission**: Use appropriate event emitters
4. **Replace manual entity creation**: Use `createUIEntityFromRecord`
5. **Replace manual error handling**: Use `createErrorHandler`

### Service Types as Reference

The Service Types store (`serviceTypes.store.svelte.ts`) serves as the complete reference implementation demonstrating all helpers in action. Use it as a template for implementing or upgrading other stores.

This comprehensive utilities library ensures consistent, maintainable, and performant store implementations across the entire application.
