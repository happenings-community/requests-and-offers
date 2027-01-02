# Frontend Error Handling API

Errors are Effect tagged errors, one file per domain in `ui/src/lib/errors/`, with shared message contexts in `error-contexts.ts`.

## Domain Errors

| File | Classes |
|---|---|
| `administration.errors.ts` | `AdministrationError`, `AdministrationStoreError`, `AdministrationsManagementError` |
| `cache.errors.ts` | `CacheNotFoundError`, `CacheValidationError` |
| `exchanges.errors.ts` | `ExchangeError` |
| `holochain-client.errors.ts` | `HolochainClientError`, `ConnectionError`, `ZomeCallError`, `SchemaDecodeError` |
| `hrea.errors.ts` | `HreaError` |
| `mediums-of-exchange.errors.ts` | `MediumOfExchangeError`, `MediumOfExchangeStoreError`, `MediumsOfExchangeManagementError` |
| `messaging.errors.ts` | `MessagingError` |
| `offers.errors.ts` | `OfferError`, `OfferStoreError`, `OffersManagementError` |
| `organizations.errors.ts` | `OrganizationError`, `OrganizationStoreError`, `OrganizationsManagementError` |
| `requests.errors.ts` | `RequestError`, `RequestStoreError`, `RequestsManagementError` |
| `runtime.errors.ts` | `AppRuntimeError` |
| `service-types.errors.ts` | `ServiceTypeError`, `ServiceTypeStoreError`, `ServiceTypesManagementError` |
| `users.errors.ts` | `UserError`, `UserStoreError`, `UsersManagementError` |
| `weave.errors.ts` | `WeaveError` |

The `*StoreError` and `*ManagementError` subclasses, where present, are kept for backward compatibility.

## Error Pattern

From `service-types.errors.ts`:

```typescript
export class ServiceTypeError extends Data.TaggedError('ServiceTypeError')<{
  readonly message: string;
  readonly cause?: unknown;
  readonly context?: string;
  readonly serviceTypeId?: string;
  readonly operation?: string;
}> {
  static fromError(
    error: unknown,
    context: string,
    serviceTypeId?: string,
    operation?: string
  ): ServiceTypeError {
    if (error instanceof ServiceTypeError) {
      return error;
    }

    const message = error instanceof Error ? error.message : String(error);

    return new ServiceTypeError({
      message: `${context}: ${message}`,
      cause: error,
      context,
      serviceTypeId,
      operation
    });
  }

  static create(
    message: string,
    context?: string,
    serviceTypeId?: string,
    operation?: string
  ): ServiceTypeError {
    return new ServiceTypeError({
      message,
      context,
      serviceTypeId,
      operation
    });
  }
}
```

Services pass `fromError` to `wrapZomeCallWithErrorFactory`, and stores pass it to `createErrorHandler`.

## Error Contexts

Each domain has a contexts object in `error-contexts.ts`, for instance:

```typescript
export const SERVICE_TYPE_CONTEXTS = {
  CREATE_SERVICE_TYPE: `Failed to ${BASE_CONTEXTS.CREATE} service type`,
  GET_SERVICE_TYPE: `Failed to ${BASE_CONTEXTS.READ} service type`,
  GET_ALL_SERVICE_TYPES: `Failed to ${BASE_CONTEXTS.LIST} service types`,
  UPDATE_SERVICE_TYPE: `Failed to ${BASE_CONTEXTS.UPDATE} service type`,
  DELETE_SERVICE_TYPE: `Failed to ${BASE_CONTEXTS.DELETE} service type`,
  // ...
} as const;
```

## Error Handling Utilities

`error-handling.ts` exports `ErrorHandling`, `ErrorRecovery`, `HolochainErrorHandling`, `UIErrorHandling` and `ErrorContext`.

## Error Boundary

`useErrorBoundary(options)`, in `ui/src/lib/composables/ui/useErrorBoundary.svelte.ts`, runs an Effect for a component and keeps its error.

```typescript
export interface ErrorBoundaryOptions {
  context: string;
  maxRetries?: number;
  enableLogging?: boolean;
  enableToast?: boolean;
  enableFallback?: boolean;
  retryDelay?: number;
  timeoutMs?: number;
}
```

It returns `state` (`isLoading`, `error`, `retryCount`, `lastRetryAt`), `execute`, `executeWithRetry`, `executeWithTimeout`, `retry` and `clearError`.
