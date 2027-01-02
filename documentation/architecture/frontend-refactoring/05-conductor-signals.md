# 5. Signals as first-class input

## Problem

**The backend already emits signals and no store reacts to the domain zomes' signals.** A dev build decodes and records them (#629).

All six domain coordinator zomes (`requests`, `offers`, `users_organizations`, `administration`, `service_types`, `mediums_of_exchange`) implement `post_commit` and call `emit_signal` with a five-variant `Signal` enum. Only `misc`, which owns no entries, does not, and the newer `exchanges` coordinator emits nothing. The `messaging` zome emits a different union, `Signal::Nudge` and `Signal::Receipt`, from `recv_remote_signal` (#213 and #364).

Since #308 (merged 17 November) `ui/src` has one signal listener: `HolochainClientService.onZomeSignal` keeps per-zome handlers and re-attaches them on every reconnect, and `messaging.store.svelte.ts:835` is the only store that uses it. Since #629 a dev build registers one handler for each of the six domain zomes, which records and does nothing else (`stores/signal-log.ts`). Messaging's handler reacts inside its store, outside the `StoreEvents` bus and so outside invariant 8.

**These signals reach only the agent whose call committed.** `post_commit` emits to the local client, so agent B's UI never hears of agent A's approval (`useApprovalWatch.svelte.ts` says so in its header comment). The cross-agent half is decided: a change on one agent reaches another agent's UI local first, then through nudges for the two flows that poll today, approval and exchange turn. A coordinator change in `administration` and in `exchanges` sends a `Nudge` carrying one `ActionHash` to the agent concerned, as `messaging` already does, and the signal routing turns the hash into a fetch and a `StoreEvents` event. No integrity zome changes, so no DNA hash change.

PR #181 states the same thing from the other side: before it, "every coordinator zome only did local `post_commit` to `emit_signal`, a cache-invalidation bus for the agent's own UI". That bus was built and never connected.

So this is not a greenfield proposal. It is finishing a half-built path, and the expensive half is already done. The default alternative, when the chat work forces the issue, is an ad hoc callback in `HolochainClientService` that reaches into a store and mutates it, which is the action at a distance the event bus exists to prevent.

## What the client actually gives you

Verified against `@holochain/client` 0.20.5, and unchanged in 0.21.0, the release paired with Holochain 0.7 that `dev` pins.
The draft #639 moves the app to Holochain 0.7.3 and `@holochain/client` 0.21.3; the signal field was not re-checked there:

```ts
// lib/api/app/types.d.ts
export type Signal =
  | { type: SignalType.App;    value: AppSignal }
  | { type: SignalType.System; value: SystemSignal };

export type AppSignal = { cell_id: CellId; zome_name: string; payload: unknown };
export type SignalCb = (signal: Signal) => void;

export interface AppClient {
  on<Name extends keyof AppEvents>(
    eventName: Name | readonly Name[],
    listener: SignalCb
  ): UnsubscribeFunction;
}
```

Three consequences for the design. The outer union is already discriminated, so no decoding is needed to route App versus System. The `payload` is `unknown` and msgpack-decoded by the client, so Schema decoding starts there and nowhere else. `on` returns an `UnsubscribeFunction`, which makes the subscription a natural scoped resource.

**Pin deliberately.** Both 0.20.5 and 0.21.0 name the decoded field `payload`; only the raw `EncodedAppSignal`, before msgpack decoding, carries it as `signal: Uint8Array`. `holochain-open-dev`'s `ZomeClient.onSignal` reads `signal.value.payload`, matching both. Any client upgrade must check this field name: 0.22.0 adds an `AppDirect` signal variant, which breaks an exhaustive switch over `SignalType`.

**Signals are send-and-forget.** The Holochain docs state that they do not wait for receiver confirmation and do not store messages if the receiver is unavailable, and no ordering guarantees are documented. A signal is a hint that something changed, never a record of what the state now is.

## Design

```mermaid
graph LR
  CD[Conductor] -->|client.on signal| SS[SignalService scoped resource]
  SS -->|Stream.async| DEC[Schema decode by zome + tag]
  DEC -->|StoreEvents vocabulary| B[storeEventBus]
  B --> CO[store-coordination]
  CO --> ST[domain stores]
  LOCAL[Local mutation] --> B
```

Local action and remote gossip arrive through one door. That is the whole idea.

### The service

```ts
// ui/src/lib/services/signal.service.ts
export interface SignalService {
  readonly stream: Stream.Stream<DecodedSignal, SignalError>;
}

export class SignalServiceTag extends Context.Tag('SignalService')<
  SignalServiceTag, SignalService
>() {}

export const SignalServiceLive = Layer.scoped(
  SignalServiceTag,
  E.gen(function* () {
    const holochain = yield* HolochainClientServiceTag;
    yield* E.promise(() => holochain.waitForConnection());
    const client = holochain.client!;

    const stream = Stream.async<DecodedSignal, SignalError>((emit) => {
      const unsubscribe = client.on('signal', (signal) => {
        if (signal.type !== SignalType.App) return;
        emit.single(decodeAppSignal(signal.value));
      });
      return E.sync(unsubscribe);   // released with the scope
    });

    return SignalServiceTag.of({ stream });
  })
);
```

`Layer.scoped` is the point. The websocket subscription is acquired when the layer builds and released when its scope closes, which is what the runtime in [proposal 1](01-application-runtime.md) owns.

### The payload contract already exists, in Rust

Do not invent one. Mirror what the zomes emit. From `dnas/requests_and_offers/zomes/coordinator/requests/src/lib.rs`, identical in all six:

```rust
#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "type")]
pub enum Signal {
  LinkCreated  { action: SignedActionHashed, link_type: LinkTypes },
  LinkDeleted  { action: SignedActionHashed, link_type: LinkTypes },
  EntryCreated { action: SignedActionHashed, app_entry: EntryTypes },
  EntryUpdated { action: SignedActionHashed, app_entry: EntryTypes, original_app_entry: EntryTypes },
  EntryDeleted { action: SignedActionHashed, original_app_entry: EntryTypes },
}
```

`#[serde(tag = "type")]` means the discriminant arrives on a `type` key, not `_tag`. The TypeScript side therefore decodes on `type` and may re-tag internally:

```ts
// Built for #629 as ui/src/lib/schemas/signals.schemas.ts, with typed link and entry names.
const Variant = <T extends string, F extends S.Struct.Fields>(tag: T, fields: F) =>
  S.Struct({ type: S.Literal(tag), ...fields });

export const ZomeSignal = S.Union(
  Variant('LinkCreated',  { action: SignedActionHashedSchema, link_type: S.Unknown }),
  Variant('LinkDeleted',  { action: SignedActionHashedSchema, link_type: S.Unknown }),
  Variant('EntryCreated', { action: SignedActionHashedSchema, app_entry: S.Unknown }),
  Variant('EntryUpdated', { action: SignedActionHashedSchema, app_entry: S.Unknown, original_app_entry: S.Unknown }),
  Variant('EntryDeleted', { action: SignedActionHashedSchema, original_app_entry: S.Unknown })
);
```

This is where Schema earns its place rather than decorating: the Rust enum is the contract, and a decode failure at this boundary is the early warning that the two sides drifted, which is exactly what a DNA upgrade causes.

**One gap to close on the Rust side, and only one.** These five variants carry entry lifecycle, not status transitions. The administration flow is where remote change matters most, since an admin accepting a user on another machine should reach that user's UI without a refresh, and `EntryUpdated` on a status entry is a weak signal for it. Either add a `StatusChanged` variant to the `administration` zome, or route on `EntryUpdated` plus the entry type and accept a coarser trigger. Start with the coarser version, which needs no Rust change at all.

**The `messaging` zome is a seventh emitter with a different shape.** PR #181 proposed `Signal::Message { stream_id, content, from }` and was closed without merging; what shipped (#213, then #364) is `Signal::Nudge { hash, from }` and `Signal::Receipt { read_up_to, from }`, sent with `send_remote_signal` and re-emitted from `recv_remote_signal`, ephemeral and not entry-derived. That is a second union, not a variant of this one, and the routing layer should keep them separate: entry lifecycle invalidates caches, messages append to a conversation.

### Routing into the existing vocabulary

```ts
// ui/src/lib/stores/signal-routing.ts
const toStoreEvent = (s: RoSignal): [keyof StoreEvents, unknown] | null => {
  switch (s._tag) {
    case 'StatusChanged':
      return s.entity === 'user'
        ? ['user:status:updated', { user: ... }]
        : ['organization:status:updated', { organization: ... }];
    ...
  }
};
```

A signal carries hashes, not entities. Routing therefore has to fetch before emitting, which means the routing step is itself an Effect and can fail. That failure must not tear down the stream; `Stream.catchAll` back into the stream, log, and continue.

### Polls give way to signals, fetching stays

Soushi, 11 December: use signals as much as possible, to be idiomatic, and less home-made polling and watching.
#649 carries it: every periodic poll is replaced by a reaction to a signal, except where no signal can arrive, and every poll that remains is named with its reason.
A signal still triggers a read and never replaces one, since signals are undelivered when the receiver is offline and carry no ordering guarantee.
A member who was away catches up through a read on open or on reconnect, not through a loop, and public data never sends a signal to every member.
Cache expiry from [proposal 4a](04a-entity-lifecycle-states.md) remains the correctness mechanism.

The periodic timers in `ui/src` at `711f26fa` (`git grep -n 'setInterval' -- ui/src`):

| Where | Every | What it does |
|---|---|---|
| `NavBar.svelte:122` | 15 s | refreshes the member's exchanges |
| `NavBar.svelte:175` | 60 s | refreshes the administrator's lists |
| `routes/admin/+page.svelte:254` | 30 s | refreshes the application queue |
| `useExchangeDetails.svelte.ts:292` | 15 s | re-reads an open exchange until it settles |
| `useApprovalWatch.svelte.ts:157` | 15 s | re-reads a pending member's status (#329) |
| `useMessagingWhileSignedIn.svelte.ts:40` | 15 s | re-reads conversations |
| `messaging.store.svelte.ts:891` | 30 s | retries messages waiting in the outbox, a write retry rather than a read |
| `useBackgroundAdminCheck.svelte.ts:63` | 60 s | re-checks whether the member is an administrator |
| `routes/+layout.svelte:514` | 15 s | network status |
| `NetworkStatusPopup.svelte:196` | 30 s | network configuration |

Which of these keeps its timer, and why, is #649's to say.
This also serves #12 (real-time signals across the app), and #51 (notifications) is meant to consume the same substrate.
#649 is on the beta 1 milestone, while [08](08-implementation-plan.md) places remote-signal work after beta 1: the two are not reconciled.

## Consequences

**Gained.** Multi-agent flows become live. The existing typed `StoreEvents` map is reused rather than duplicated, so [proposal 2](02-store-coordination.md)'s routing table handles remote events with no new concepts. Because the subscription is a scoped resource, connection loss and reconnection have a defined shape.

**Paid.** Much less than first estimated, because the emitting side exists. A signal referring to an entry the local agent cannot yet fetch is normal and must be tolerated. Echo suppression is needed, since an agent receives signals for its own writes and would otherwise double-apply them; suppress by action hash against a short-lived set of locally originated hashes.

**Version risk.** Issue #193's upgrade to `@holochain/client` `0.21.0` kept the decoded signal field as `payload`, so it did not touch signal handling. The next release does: 0.22.0 adds an `AppDirect` signal variant. Decoding in one place means that upgrade touches one file. Wiring signals ad hoc across the chat work first means it touches all of them.

## Alternatives considered

**Callback into stores directly.** Fastest, and it recreates the untraceable handler graph that proposal 2 exists to remove.

**`holochain-open-dev`'s `ZomeClient.onSignal`.** Good prior art for the role and zome filtering, but it is a Lit-oriented package (`lit ^3.0.2`, `@lit/context`, Shoelace) and would pull a component framework into a Svelte app for one method. Copy the filtering logic, not the dependency.

**Skip signals, poll only.** Viable. It is what the app does today, and it is why the app is not live.

## Migration

Frontend only for the first three steps, because the zomes already emit.

1. Add `ZomeSignal` mirroring the Rust enum, and `SignalServiceLive`. Log decoded signals to the event log from [proposal 7](07-development-message-log.md) and ship nothing else. This alone proves the contract without changing behaviour.
2. Route `service_types` signals into the store event vocabulary. Verify with one agent: its own commit reaches its own stores through the bus. Cross-agent delivery is the nudge work for approval and exchange turn, not service types (decided 20 November).
3. Extend to the remaining five domains. Coarse status routing via `EntryUpdated` plus entry type.
4. Optional Rust change: add `StatusChanged` to the `administration` zome only if step 3 proves too coarse in use.

## Verification

- A two-agent Sweettest plus e2e run for the two flows the nudges cover: an administrator accepts a member and the accepted member's UI reflects it, and the counterparty's exchange move reaches the other party's UI, both with no manual refresh. Service types are verified on one agent, since their `post_commit` signals reach only the author's own client.
- A test that drops the websocket mid-stream and asserts the scoped subscription is released and re-acquired without duplicate handlers.
- An echo test: agent A creates an offer and its own store applies the change exactly once.
