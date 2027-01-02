# UI Types and Schemas Documentation

This document details the type system and schema validation approach used in the Requests and Offers application.

## Type Architecture

The application uses a layered type architecture that maps between different representations of data:

1. **DHT Types**: Raw data structures stored in Holochain DHT
2. **UI Types**: Enhanced types for frontend use with additional metadata
3. **Form Types**: Specialized types for user input forms
4. **API Types**: Types for external API communication

### Type Organization

```
ui/src/lib/types/
├── holochain.ts       # DHT types (`*InDHT`)
├── ui.ts              # UI types (`UI*`)
├── hrea.ts            # hREA types
├── component.ts       # Component prop types
└── store-helpers.ts   # Types of the store helpers
```

## Schema Validation

The application uses Effect Schema for robust validation at key boundaries:

```
ui/src/lib/schemas/
├── service-types.schemas.ts   # Service types
├── requests.schemas.ts        # Requests
├── offers.schemas.ts          # Offers
└── ...                        # One file per domain, plus common and holochain
```

### Schema Strategy

Validation is applied at three key boundaries:

1. **User Input**: Validate form data before submission
2. **Service Layer**: Validate data before sending to Holochain
3. **Store Processing**: Validate data before updating UI state

## Core Type Patterns

### Entity Base Types

All entities follow a consistent pattern with DHT and UI variants:

```typescript
// DHT type, ui/src/lib/types/holochain.ts
export type ServiceTypeInDHT = {
  name: string;
  description: string;
  technical: boolean;
};

// UI type, ui/src/lib/types/ui.ts
export type UIServiceType = ServiceTypeInDHT & {
  original_action_hash: ActionHash;
  previous_action_hash: ActionHash;
  creator?: ActionHash;
  created_at?: number;
  updated_at?: number;
  status: 'pending' | 'approved' | 'rejected';
};
```

### Form Input Types

A form type differs from the DHT type only where the form collects something else.
`UserFormInput` (`users.schemas.ts`) splits the `name` field in two: see [schemas](api/frontend/schemas.md#user-schemas).

### Tagged Error Types

Each domain has a tagged error, `ServiceTypeError` for service types: see [errors](api/frontend/errors.md).

## Schema Examples

From `ui/src/lib/schemas/service-types.schemas.ts` (annotations left out):

```typescript
export class ServiceTypeInDHT extends Schema.Class<ServiceTypeInDHT>('ServiceTypeInDHT')({
  name: Schema.String.pipe(Schema.minLength(2), Schema.maxLength(100)),
  description: Schema.String.pipe(Schema.minLength(10), Schema.maxLength(500)),
  technical: Schema.Boolean
}) {}
```

## Type Transformations

Stores turn a record into a UI entity with `createUIEntityFromRecord`.
From `serviceTypes.store.svelte.ts`:

```typescript
const createUIServiceType = createUIEntityFromRecord<ServiceTypeInDHT, UIServiceType>(
  (entry, actionHash, timestamp, additionalData) => ({
    ...entry,
    original_action_hash: actionHash,
    previous_action_hash: actionHash,
    creator: additionalData?.authorPubKey as ActionHash | undefined,
    created_at: Math.floor(timestamp / 1000),
    updated_at: Math.floor(timestamp / 1000),
    status: (additionalData?.status as 'pending' | 'approved' | 'rejected') || 'approved'
  })
);
```

## Branded Hash Types

The application uses branded types to distinguish `OriginalActionHash` (immutable entity identity) from `PreviousActionHash` (update chain head) at compile time. These are defined in `ui/src/lib/schemas/holochain.schemas.ts`:

```typescript
// Compile-time distinct hash types — zero runtime cost
export type OriginalActionHash = ActionHash & { readonly __brand: 'OriginalActionHash' };
export type PreviousActionHash = ActionHash & { readonly __brand: 'PreviousActionHash' };

// Cast helpers
export const asOriginalActionHash = (hash: ActionHash): OriginalActionHash =>
  hash as OriginalActionHash;
export const asPreviousActionHash = (hash: ActionHash): PreviousActionHash =>
  hash as PreviousActionHash;
```

All non-exchange UI entity types (`UIUser`, `UIServiceType`, `UIRequest`, `UIOffer`, `UIOrganization`, `UIStatus`) require both `original_action_hash` and `previous_action_hash` fields. Exchange types use a separate `actionHash` field since they follow a proposal/agreement lifecycle rather than standard CRUD updates.

See [Action Hash Type Safety](action-hash-type-safety.md) for the full technical specification.

## Best Practices

1. **Consistent Naming**: Follow established naming conventions
   - `*InDHT` for Holochain data types
   - `UI*` for frontend-enhanced types
   - `*FormInput` for form data types

2. **Explicit Transformations**: Always use explicit transformation functions
   - `createUI*` for DHT → UI conversions

3. **Schema Validation**: Apply schemas at all key boundaries
   - User input validation
   - Service method parameter validation
   - Response data validation

4. **Error Types**: Use tagged errors with informative contexts
   - Define domain-specific error hierarchies
   - Include relevant context in error payloads

5. **Documentation**: Document complex types and transformations
   - Explain the purpose of each type
   - Document relationships between types

## Type Lifecycle

A typical data flow through the type system:

1. **User Input** → Form validation using `*FormInput` types and schemas
2. **Form Submission** → Transform to `*InDHT` type for Holochain
3. **Service Layer** → Validate using schemas before sending to Holochain
4. **Holochain Response** → Transform to `UI*` type for frontend use
5. **Store Update** → Store and distribute `UI*` entity through the application
6. **Component Rendering** → Components consume and display `UI*` entities

## Implementation Status

| Domain            | Type Implementation | Schema Implementation | Notes                               |
| ----------------- | ------------------- | --------------------- | ----------------------------------- |
| ServiceTypes      | ✅ Complete         | ✅ Complete           | Full type safety with schemas       |
| Requests          | ✅ Complete         | ✅ Complete           | Full type safety with schemas       |
| Offers            | ✅ Complete         | ✅ Complete           | Full Effect-TS implementation       |
| Users             | ✅ Complete         | ✅ Complete           | Full type safety with schemas       |
| Organizations     | ✅ Complete         | ✅ Complete           | Enhanced with full_legal_name field |
| Administration    | ✅ Complete         | ✅ Complete           | Full type safety with schemas       |
| Exchanges         | ✅ Complete         | ✅ Complete           | Full Effect-TS implementation       |
| MediumsOfExchange | ✅ Complete         | ✅ Complete           | Full Effect-TS implementation       |
