# Frontend Schema Validation API

Effect Schema validation system for type-safe data validation across all layers.

## Schema Architecture

Strategic validation boundaries using Effect Schema for input validation, data transformation, and type safety.

### Where they live

One file per domain in `ui/src/lib/schemas/`, plus `common.schemas.ts` for what domains share and `holochain.schemas.ts` for Holochain types.
Schemas are imported from the `effect` package (`import { Schema } from 'effect'`).

## Domain Schemas

### Service Type Schemas

**File**: `ui/src/lib/schemas/service-types.schemas.ts`

`ServiceTypeInDHT`, `UpdateServiceTypeInput`, `UIServiceType`, `ServiceTypeLinkInput`, `UpdateServiceTypeLinksInput`, `GetServiceTypeForEntityInput`, `ServiceTypesCollection`, `ServiceTypeRecordSchema`, `ServiceTypeRecordOrNullSchema`, `ServiceTypeRecordsArraySchema`, `ActionHashArraySchema`, `StringArraySchema`, `VoidResponseSchema`, `UpdateServiceTypeInputSchema`.

### Request Schemas

**File**: `ui/src/lib/schemas/requests.schemas.ts`

`RequestInDHT`, `RequestInput`, `UIRequest`, `GetRequestsByUserInput`, `GetRequestsByOrganizationInput`, `UpdateRequestInput`, `RequestRecordSchema`, `RequestRecordOrNullSchema`, `RequestRecordsArraySchema`, `BooleanResponseSchema`.

### User Schemas

**File**: `ui/src/lib/schemas/users.schemas.ts`

User profile schemas, plus the form-collection split that separates the DHT `name` field into given and family name inputs. `UserInDHT` is unchanged — `name` remains a single string — so there is no DNA bump and no data migration. The split lives only at the form boundary.

```typescript
// Form-collection shape: name split into two required fields.
// Mononymous users enter "." in family_name as an explicit declaration.
export const UserFormInputSchema = S.Struct({
  given_name: S.String.pipe(S.minLength(1), S.maxLength(100)),
  family_name: S.String.pipe(S.minLength(1), S.maxLength(100)),
  nickname: S.String.pipe(S.minLength(1), S.maxLength(50)),
  // ...remaining fields identical to UserInDHTSchema
});

/** Form → DHT: joins the two fields with a single space. Mononyms become "Sting ." */
export const formInputToDHT = (input: UserFormInput): UserInDHT => /* ... */;

/** DHT → form, for edit-mode pre-fill: first-space split, so compound family
 *  names ("del Carmen Rodriguez") are preserved. Mononyms get an empty
 *  family_name rather than an inherited dot. */
export const dhtToFormInput = (user: UserInDHT): UserFormInput => /* ... */;

/** Display helper: strips the " ." sentinel from a stored name.
 *  Embedded dots ("Dr. Smith", "J. R. R. Tolkien") are preserved. */
export const formatUserName = (name: string | null | undefined): string => /* ... */;
```

The trailing dot in a stored mononym (`"Sting ."`) is a vetting marker only; `formatUserName` strips it at every display site so it never reaches the UI. The action hash on a user record remains the canonical identity reference — names are display labels.

### Common Schemas

**File**: `ui/src/lib/schemas/common.schemas.ts`

`TimePreferenceSchema`, `InteractionTypeSchema`, `ContactPreferenceSchema`, `TimeframePresetSchema`, `TimeframeSchema`, `TimeEstimateSchema`, `ListingAmountSchema`, `ListingFiguresFields`.

## Branded Hash Types

**File**: `ui/src/lib/schemas/holochain.schemas.ts`

Compile-time distinct types that prevent accidental swapping of original and previous action hashes:

```typescript
// Branded action hash types — zero runtime cost
export type OriginalActionHash = ActionHash & { readonly __brand: 'OriginalActionHash' };
export type PreviousActionHash = ActionHash & { readonly __brand: 'PreviousActionHash' };

/** Cast an ActionHash as an OriginalActionHash (zero-cost, compile-time only) */
export const asOriginalActionHash = (hash: ActionHash): OriginalActionHash =>
  hash as OriginalActionHash;

/** Cast an ActionHash as a PreviousActionHash (zero-cost, compile-time only) */
export const asPreviousActionHash = (hash: ActionHash): PreviousActionHash =>
  hash as PreviousActionHash;
```

These types correspond to Rust newtypes `OriginalActionHash` and `PreviousActionHash` in `dnas/requests_and_offers/utils/src/types.rs`. The `#[serde(transparent)]` attribute on the Rust side ensures wire format compatibility — no migration needed.

See [Action Hash Type Safety](../../action-hash-type-safety.md) for the full specification.

## Validation Integration

### Service Layer Validation

Schemas integrate with services for input/output validation and type safety.

### Store Layer Validation

Strategic validation at store boundaries for data integrity.

This schema system provides comprehensive type safety and validation across the application.
