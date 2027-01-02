# 2. A single coordination module

## Problem

47 `storeEventBus.on` sites at `711f26fa` (42 at `bc0c0ac5`, 47 at `f5c799ad`, 48 at `fb7092e8`). The distribution matters more than the total:

| Location | Count | Character |
|---|---|---|
| `stores/hrea.store.svelte.ts` | 19 | Cross-domain reactions buried in a store factory: 18 in `createEventSubscriptions`, and `exchanges:loaded` (#556) |
| `utils/store-helpers/event-helpers.ts` | 7 | Generic factory, one per lifecycle event kind |
| `components/hrea/test-page/*` | 12 | Dev-only surface |
| Production components and routes | 9, in 6 files | `ActionBar` 2, `NavBar` 1, `UserDetailsModal` 1, `admin/+page` 2, `admin/users/status-history/+page` 2, `admin/organizations/status-history/+page` 1 |

The production problem is 19 plus 9: the `hrea.store` factory and the production components, not the total. Every component subscriber unsubscribes correctly, so this is not a leak. It is a traceability problem: the `StoreEvents` map declares 35 typed events, the emit sites are clean, and the handler graph is readable nowhere.

The chain that motivates the work: `administration.store` emits `user:accepted`, `hrea.store` reacts inside its own factory by conditionally creating an hREA agent. Nothing in either file tells you the other exists.

## Design

The module is on `dev` since #671 (PR 1.1), wired in the root layout with an empty routing table; the listing below is illustrative, and `stores/store-coordination.ts` holds the real shape, a `ROUTES` array.
No reaction has moved into it yet.

One module owns every cross-domain subscription. Stores emit. Coordination routes. Components read reactive state and never subscribe.

```ts
// ui/src/lib/stores/store-coordination.ts
import { storeEventBus } from './storeEvents';
import hreaStore from './hrea.store.svelte';
import administrationStore from './administration.store.svelte';

type Unsubscribe = () => void;

/**
 * Every cross-domain reaction in the application, in one readable list.
 * Called once at app boot. Returns a disposer for tests and HMR.
 */
export function initializeCoordination(): Unsubscribe {
  const subs: Unsubscribe[] = [
    // Identity accepted -> hREA agent exists
    storeEventBus.on('user:accepted', ({ user }) => {
      hreaStore.handleUserAccepted(user);
    }),
    storeEventBus.on('organization:accepted', ({ organization }) => {
      hreaStore.handleOrganizationAccepted(organization);
    }),

    // Taxonomy approved -> hREA resource specification exists
    storeEventBus.on('serviceType:approved', ({ serviceType }) => {
      hreaStore.handleServiceTypeApproved(serviceType);
    }),
    storeEventBus.on('mediumOfExchange:approved', ({ mediumOfExchange }) => {
      hreaStore.handleMediumOfExchangeApproved(mediumOfExchange);
    }),

    // Intent published -> hREA proposal exists
    storeEventBus.on('request:created', ({ request }) => {
      hreaStore.handleRequestCreated(request);
    }),
    storeEventBus.on('offer:created', ({ offer }) => {
      hreaStore.handleOfferCreated(offer);
    }),

    // Administration mirrors status into the domain stores
    storeEventBus.on('administrator:added', ({ administrator }) => {
      administrationStore.syncAdministrator(administrator);
    })
  ];

  return () => subs.forEach((off) => off());
}
```

Boot:

```ts
// ui/src/routes/+layout.svelte, at the top level of the script: an $effect here would run after
// every child's effects and miss what they emit
onDestroy(initializeCoordination());
```

```mermaid
sequenceDiagram
  participant U as administration.store
  participant B as storeEventBus
  participant C as store-coordination
  participant H as hrea.store
  U->>B: emit user:accepted
  B->>C: route
  C->>H: handleUserAccepted(user)
  H->>H: create hREA agent if absent
  H->>B: emit hrea:agent:created
```

### What each layer may do after this

| Layer | May emit | May subscribe |
|---|---|---|
| Service | no | no |
| Store | yes | only to its own domain's events, via `event-helpers` |
| Coordination | no | yes, to anything |
| Composable | yes, through a store | no |
| Component | no | no |

The seven factory subscriptions in `event-helpers.ts` stay. They are a store subscribing to its own domain's lifecycle events, which is not cross-domain coupling.

### The hREA test page

Its 12 subscriptions are a dev surface exercising hREA directly. They are exempt, and the exemption is documented rather than silent. If that page ever becomes a production surface, its subscriptions move here.

## Consequences

**Gained.** The `user:accepted` chain becomes one readable line. New contributors can answer "what happens when a user is accepted" by reading one file. Ordering between reactions to the same event becomes explicit and testable, which it is not today.

**Paid.** One file grows toward 30 entries. Mitigate by grouping under comment headers by source domain, not by extracting sub-modules, which would recreate the problem. A store method called only from coordination looks unused to a naive reader; name those methods `handle*` so the convention carries the meaning.

**Risk.** Moving a subscription out of `hrea.store`'s factory changes when it registers. Today it registers at store construction, which happens at module import. After the change it registers at layout mount. Any event emitted between those two points is lost. Audit for boot-time emits before moving.

## Alternatives considered

**Foldkit's parent `update`.** This is the same idea, and it is what the proposal borrows. Rejected as a wholesale pattern because full envelope wrapping of child messages costs more than it returns here; Foldkit ships six dedicated lint rules to police that convention, which is a fair measure of its friction.

**Keep subscriptions local, add a doc.** Documentation of a graph nobody can see from the code drifts within a release.

**Move to the Effect-based bus in `utils/eventBus.effect.ts`.** Already exists and is unused by the stores. Worth doing eventually, orthogonal to this proposal, and it would make coordination handlers Effects rather than callbacks. Deferred so that this change stays a move rather than a rewrite.

## Migration

1. Create `store-coordination.ts` with the module docstring and an empty list. Wire it in `+layout.svelte`. Done in #671.
2. Move the 18 `hrea.store` subscriptions across, one commit per source domain. The 18 handlers already exist (`createEventHandlers`, `hrea.store.svelte.ts:362` at `711f26fa`) and are wired through `createEventSubscriptions` (`:617`), so this is a pure move.
   The 19th subscription, `exchanges:loaded` (`:3061`), sits outside it and moves too.
3. Move the 9 production component and route subscriptions, in 6 files.
4. Add an ESLint `no-restricted-imports` rule forbidding `storeEvents` in `components/` and `routes/`, with an override for `components/hrea/test-page/`.

## Verification

- `grep -rl "storeEventBus.on" ui/src/lib/components ui/src/routes` returns only `components/hrea/test-page/` paths.
- `grep -c "storeEventBus.on" ui/src/lib/stores/hrea.store.svelte.ts` returns 0.
- A unit test asserting that emitting `user:accepted` on a fresh bus with coordination initialized calls `hreaStore.handleUserAccepted` exactly once.
