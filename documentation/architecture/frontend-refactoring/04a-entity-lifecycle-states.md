# 4a. Entity lifecycle as a tagged union

## Problem

All eleven stores expose the same shape at `711f26fa`: a data array, `loading`, and a nullable error. Ten declare it as the literal `loading: boolean`; `weave` reads a `let loading` rune through `get loading()` (`weave.store.svelte.ts:23`, `:277`). The two newest, `exchanges` and `messaging`, copied it.

```
offers.store.svelte.ts:60            readonly loading: boolean;
serviceTypes.store.svelte.ts:54      readonly loading: boolean;
organizations.store.svelte.ts:90     readonly loading: boolean;
users.store.svelte.ts:75             readonly loading: boolean;
mediums_of_exchange.store.svelte.ts:156
requests.store.svelte.ts:84
administration.store.svelte.ts:89
hrea.store.svelte.ts:115
exchanges.store.svelte.ts:35
messaging.store.svelte.ts:111
```

Three independent fields express eight combinations, of which roughly four are meaningful. `loading: true` with a populated array and a non-null error is representable and means nothing. Nothing forces a component to handle any particular case, so components handle the two they thought of.

The specific gap that costs the most: with a cache that expires, "we have data and are refreshing it" and "we have data and it is past its expiry" are both `loading: false` with a full array. The UI cannot distinguish stale from fresh, so it renders stale data as though it were current.

## Design

Six states, not four, and the data each one holds is a parameter: a plain array for a list read whole, a `Collection` (§ Paged collections) for a list read by pages. This borrows Foldkit's `AsyncData`, whose six-state union is the part of that framework most directly applicable here, precisely because it was designed against a cache.

```ts
// ui/src/lib/schemas/entity-state.schemas.ts
import { Schema as S } from 'effect';

export const EntityState = <D, DI, E, EI>(
  data: S.Schema<D, DI>,
  error: S.Schema<E, EI>
) =>
  S.Union(
    S.Struct({ _tag: S.Literal('Idle') }),
    S.Struct({ _tag: S.Literal('Loading') }),
    S.Struct({ _tag: S.Literal('Refreshing'), data }),
    S.Struct({ _tag: S.Literal('Stale'), data, expiredAt: S.Number }),
    S.Struct({ _tag: S.Literal('Failure'), error }),
    S.Struct({ _tag: S.Literal('Success'), data, fetchedAt: S.Number })
  );
```

| State | Meaning | Typical UI |
|---|---|---|
| `Idle` | Never requested | Nothing, or a prompt |
| `Loading` | First request in flight, no data | Skeleton |
| `Refreshing` | Request in flight, previous data held | Data plus a subtle indicator |
| `Stale` | Data held, past cache expiry, no request in flight | Data plus a refresh affordance |
| `Failure` | No usable data | Error state with retry |
| `Success` | Data held, within expiry | Data |

The legal transitions:

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> Loading: fetch
  Loading --> Success: ok
  Loading --> Failure: err
  Success --> Stale: expiry elapsed
  Success --> Refreshing: fetch
  Stale --> Refreshing: fetch
  Refreshing --> Success: ok
  Refreshing --> Stale: err with data held
  Refreshing --> Loading: paged list dropped, too far behind
  Failure --> Loading: retry
```

`Refreshing` on failure degrades to `Stale`, not to `Failure`. Data already on screen must not be replaced by an error because a background refresh failed.

### Store surface

```ts
export interface ServiceTypesStore {
  readonly state: EntityState<readonly UIServiceType[], ServiceTypeError>;
  // derived conveniences, so components rarely match by hand
  readonly data: readonly UIServiceType[];   // [] unless the state carries data
  readonly isBusy: boolean;                  // Loading or Refreshing
}
```

Keeping `data` and `isBusy` as derived getters is what makes this migratable one component at a time. The union is the source of truth; the two getters are a compatibility surface that can be deleted per component as each one learns to match.

### Component surface

```svelte
{#if state._tag === 'Idle' || state._tag === 'Loading'}
  <SkeletonList />
{:else if state._tag === 'Failure'}
  <ErrorState error={state.error} onRetry={refresh} />
{:else}
  <ServiceTypeList items={state.data} stale={state._tag === 'Stale'} busy={state._tag === 'Refreshing'} />
{/if}
```

## Paged collections

[Pagination](../pagination.md) (#626, proposed for beta 1) describes how collection reads page.
This section says how a store holds the result; it adds no rule to the read, and follows that note if it changes.

A read takes `{ limit, before, since }` and returns `{ items, next }`.
Each item carries its key and its original action hash.
A paged list is one value inside the union, not a second union beside it:

```ts
// ui/src/lib/schemas/entity-state.schemas.ts
const Row = <A, I>(item: S.Schema<A, I>) =>
  S.Struct({
    key: PageKey,                        // week, timestamp, create_link_hash
    originalActionHash: ActionHashSchema,
    item
  });

export const Collection = <A, I>(item: S.Schema<A, I>) =>
  S.Struct({
    rows: S.Array(Row(item)),            // one per original hash, sorted by key, newest first
    next: S.NullOr(PageKey),             // the cursor; null is the only end
    syncedAt: S.Number,                  // reader's clock when the first load or last complete refresh began
    arrived: S.Array(Row(item)),         // the delta not yet shown: "N new"
    paging: S.Union(
      S.Struct({ _tag: S.Literal('Rest') }),
      S.Struct({ _tag: S.Literal('FetchingNext') }),
      S.Struct({ _tag: S.Literal('NextFailed'), error: PageError }),
      S.Struct({ _tag: S.Literal('LookFurther') })
    )
  });
```

`ActionHashSchema` is in `ui/src/lib/schemas/holochain.schemas.ts`; `PageKey` and `PageError` stand for schemas that are not written yet.

| What the list must say | Where it is |
|---|---|
| The pages held | `rows`, merged; page boundaries are not kept, since nothing reads them |
| The cursor | `next`, the last index link examined, which is not always the last row |
| Is there more | `next !== null`. A page can be short or empty and still have a `next` |
| The delta | `arrived`, applied on click or when the reader is at the top, never pushing the rows being read |
| The age | `syncedAt`, which is also what the next refresh sends as `since`, less one day |

For a `Collection` the age is `syncedAt`, not the union's `fetchedAt`, since the refresh marker has to be when the load began.

**Loading the next page is not `Refreshing`.**
The state stays `Success` or `Stale` and `paging` moves, so the rows stay and the indicator sits below the last one.
A failure there keeps the rows and `next`.
After five calls in a row that return no item, `paging` is `LookFurther` and the list waits for the reader.

**A refresh** is `Refreshing`.
It asks with `limit: 100` and `since`, and merges by original hash, the newer key winning.
It is complete when `next` is `null` or is at or below the list's own `next`; rows below that point are ignored, since scrolling brings them.
A row already held is replaced, and moves if its key is newer; a new one goes to `arrived`.
`syncedAt` moves only when the refresh is complete, and a failed or partial one leaves it where it was.
If it is still not complete after five pages, the store drops the list and loads the first page again.

**Edits and removals** give no new index link, so the refresh cannot see them.
`get_changed_*` takes the original hash and revision of the rows on screen, and the rows it names change or leave in place.
`next` and `syncedAt` do not move.
For members and organisations the refresh also compares those held with the accepted index, to learn who left.

**A create** returns a row with its key, and it goes into `rows` at that key.

**A filter is another collection.**
A store holds one `EntityState` of a `Collection` per collection and filter, and never merges a filtered list into the main one, since their keys and their gaps differ.

**Lists that do not page** (the service type status lists, and conversations, which already read a delta) keep `S.Array(item)` or their own shape, with the same six states.

### Not settled here

- The order of the members list: #626 pages it newest accepted first, #702 sorts it by name once everything is loaded, and #638 asks which one.
- A listing whose link has arrived and whose record cannot be read yet. A comment on #626 suggests the page returns those hashes; if it does, the `Collection` needs a field for them.
- Whether a list page reads its title, status and service type from the link tag (#626, open question 1).

## What the cache keeps

**Proposed rule: a record is cached under its own action hash and never expires. Only pointers and link lists age.**

An action hash names one immutable record, so a record already read is never wrong.
What changes is which record is current, and which records a list holds.

| Kept | Key | Ages |
|---|---|---|
| Record (one revision) | its own action hash | no; it leaves only to make room |
| Pointer, original hash to latest revision | original action hash | yes, and `get_changed_*` or a signal moves it sooner |
| Link list (a `Collection`'s `rows` and `next`) | collection and filter | yes, through `syncedAt` |

So expiry makes the store ask which revision is current, and read a record only when the answer names a hash it does not hold.
`get_changed_*` already has this shape: it takes the revisions held and returns a record only for a listing whose revision moved.
hREA's GraphQL adapter is the model on the record side: `getEntries` keeps each revision by its hash and asks for the missing ones in one `get_generic_entries` call (`modules/vf-graphql-holochain/src/util.ts` in `h-REA/hREA`).
A UI entity also carries data read through links (service types, mediums, creator, organisation), which ages as link lists do and is not part of the record.

**The rule stops at the page read.**
A page resolves every item it returns in the zome, so a refresh's one-day overlap sends again records the store holds.
The rule is that the interface never makes a call for a revision it holds.
Whether a page should return hashes alone for those is not in #626.

**Today the opposite holds.** Entries are stored under the original action hash with the latest revision as their value, and the whole entry expires (`CACHE_EXPIRY`, `utils/constants.ts`), so an unchanged revision is read again after it, and a remote change is served stale until then.

**The test that will hold it:** `ui/tests/unit/utils/record-cache.test.ts`, case `a revision already held is not read again`. It does not exist yet.
It reads a record, moves the clock past every expiry, answers the pointer with the same revision hash, and asserts the service was asked for the record once; with a new revision hash, twice.

This rule is requirement R5 of #650, which feeds three open questions and settles none of them: whether records and pointers are cached apart (`cache-keys`), where the cache lives (`cache-home`), and how much of it lands with the Effect 4 upgrade (`cache-alpha3`).

## Consequences

**Gained.** Illegal states stop being representable. `Stale` becomes visible to the UI, which is the only way a cache with expiry can be honest with a user. Exhaustive matching means a new state cannot be added without every consumer being forced to consider it.

**Paid.** Every component that reads a store touches this. The derived-getter compatibility surface keeps that cost incremental rather than a single large change.

**Known trap, inherited.** Foldkit documents that combining several `AsyncData` values is all-or-nothing on data: one input without data collapses the combined result. Their doc calls this forced rather than a bug. If a view combines three stores, decide deliberately whether one `Loading` should blank the whole view, and prefer combining at the component level over a generic `combine` helper.

## Alternatives considered

**Four states** (`NotAsked`, `Loading`, `Failed`, `Loaded`), as in the original note. Rejected: it cannot express `Refreshing` or `Stale`, which are the two the cache actually needs.

**Keep the booleans, add a `stale` flag.** Four independent fields instead of three. Rejected, it makes the combinatorial problem worse.

**`Effect.Cause` or `Exit` as the state type.** Models success and failure well, models "have data, refreshing" not at all.

## Migration

Per domain, starting with Service Types as the reference implementation, matching how previous standardizations were done here.

1. Add `entity-state.schemas.ts` and the transition helpers.
2. Convert `serviceTypes.store` to hold `EntityState` internally, keeping `loading` and the error field as derived getters so nothing downstream breaks.
3. Convert Service Types components to match on `_tag`. Delete the compatibility getters for that domain.
4. Repeat per domain. Nine more, `exchanges` and `messaging` included.

Service types do not page, so the reference domain does not exercise `Collection`.
Requests, offers, members and organisations do: #637 and #638 build the paged reads on beta 1, before this phase, so their conversion starts from the paged stores they leave and moves what they hold into `Collection`.

## Verification

- A property test over the transition function: no sequence of events produces a state carrying both an error and data, and `Refreshing` failure always yields `Stale`.
- `grep -rn "loading: boolean" ui/src/lib/stores/` returns nothing when the last domain lands.
- A component test asserting that a failed background refresh leaves the previously rendered rows on screen.
- A property test over the merge: no sequence of pages and refreshes yields two rows with one original hash, or rows out of key order.
- A test that a partial refresh leaves `syncedAt` where it was, and that a failed next page keeps the rows and `next`.
- `record-cache.test.ts`, above.
