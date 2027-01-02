# 7. A development message log

## Problem

The interesting bugs in a peer-to-peer application are ordering bugs across agents. When a user is accepted on agent A and the hREA agent fails to appear on agent B, the question is which events fired, in what order, and what each store held at the time. Before this proposal the answer was `console.log` archaeology, plus one legacy affordance:

```ts
// ui/src/lib/stores/storeEvents.ts
emitStatusUpdate(event, payload, source = 'unknown'): void {
  console.log(`🚀 Emitting status update event: ${String(event)} from ${source}`, payload);
  this.emit(event, payload);
}
```

That method (on `StoreEventBus`, called from the administration store's `emitUserStatusUpdated` and `emitOrganizationStatusUpdated`) existed for exactly two events and logged to a console that nobody can export; PR 0.2 (#547) deleted it. It was evidence the need is real and the answer of the time inadequate.

The typed `StoreEvents` map already makes a faithful log possible in a few dozen lines. This is the cheapest item on the list and the one most likely to pay for itself during proposal 5.

## Design

Not time travel. Just the log.
Built by #545 in `ui/src/lib/stores/event-log.ts`; the samples below are the design's sketch, and the source file is the reference.
No store slice is recorded.

```ts
// ui/src/lib/stores/event-log.ts
// `import.meta.env.DEV` is read where it is needed, not imported: Vite replaces it with a
// literal, so a production build drops the recording, and SvelteKit 3's rename of
// `$app/environment` to `$app/env` does not touch the log.
import type { StoreEvents } from './storeEvents';

export type LogEntry = {
  readonly seq: number;
  readonly at: number;
  readonly event: keyof StoreEvents | `signal:${ZomeName}`;
  readonly payload: unknown;
  readonly origin: 'local' | 'signal';
  readonly source?: string;      // the store call behind a status event
};

const CAPACITY = 500;

class EventLog {
  private buffer: LogEntry[] = [];
  private seq = 0;

  record(event: keyof StoreEvents, payload: unknown, origin: LogEntry['origin'], source?: string) {
    if (!import.meta.env.DEV) return;
    const entry = { seq: this.seq++, at: Date.now(), event, payload, origin, source };
    this.buffer.push(entry);
    if (this.buffer.length > CAPACITY) this.buffer.shift();
  }

  entries(): readonly LogEntry[] { return this.buffer; }
  clear() { this.buffer = []; this.seq = 0; }
  export(): string { return JSON.stringify(this.buffer, replacer, 2); }
}

export const eventLog = new EventLog();
```

Wired at the one place every event already passes through:

```ts
// storeEvents.ts, inside emit()
emit<K extends keyof StoreEvents>(event: K, payload: StoreEvents[K]): void {
  eventLog.record(event, payload, currentOrigin());
  ...
}
```

Exposed for the browser console, which is where it will actually be used:

```ts
if (import.meta.env.DEV && typeof window !== 'undefined') {
  (window as any).__roEventLog = eventLog;
}
```

```mermaid
graph LR
  L[Local mutation] --> E[storeEventBus.emit]
  S[Conductor signal] --> E
  E --> LOG[eventLog ring buffer, dev only]
  E --> H[handlers]
  LOG --> EXP[JSON export]
  EXP --> BUG[Attach to a bug report]
```

### Hash rendering

`ActionHash` is a `Uint8Array` and serializes to a useless object. The `replacer` must call `encodeHashToBase64` on anything hash-shaped, or the export is unreadable, which is the same reason the existing `console.log` calls are hard to use.

### What an entry keeps

A store event's payload can be a member's whole profile, and the export is made to be attached to a public bug report. `record` therefore keeps the payload's shape and its hashes, and drops every text, number, date and picture (#699). The handlers still receive the whole payload. A signal is recorded as its variant, its type and its action hash (#629). The samples above predate both rules: `record` cuts the payload before storing it, and a store slice, if one is ever added, follows the same rule.

### Two-agent correlation

A log is worth much more when two of them can be lined up. Each entry carries `at` from the local clock, which is enough to correlate manually across two browser windows on one machine, which is how the app is developed. Do not build clock synchronization. If ordering across agents needs to be provable rather than inspectable, that is a different tool.

## Consequences

**Gained.** A reproducible artifact to attach to a bug report. Direct support for [proposal 5](05-conductor-signals.md): the `origin` field answers "did a store say this, or did a zome signal it", which is the first question in every signal bug, including echo suppression. Until signals are routed onto the bus (PR 3.3), the domain zomes' signals go straight to the log, and they are always this agent's own commits (#629).

**Paid.** Almost nothing. Guarded by `dev`, so it compiles out of production builds. The ring buffer is bounded. A slice snapshot was left out: deep-cloning a store's data on every event would be noticeable on list-heavy admin screens.

**Superseded.** `emitStatusUpdate` and its emoji `console.log` were deleted in PR 0.2 (#547). It was the same idea, worse, for two events; the two status events now go through `emit`, which records their `source` in the log.

## Alternatives considered

**Full time travel, as Foldkit's DevTools provide.** Foldkit can replay because it has one Model and a pure `update`. Eleven independent rune stores have no single snapshot to restore. Genuinely blocked, not merely expensive, unless [proposal 6](06-pure-state-modules.md) lands for every domain first, at which point replaying per domain becomes possible and this document can be revisited.

**Redux DevTools protocol.** Would give a real UI for free. Rejected as a first step: the adapter work exceeds the value of a `console.table`, and the protocol assumes a single store.

**A Svelte panel in the app.** More discoverable than the console, more code, and it renders inside the app whose state is under investigation. Console first.

## Migration

Two pull requests, as doc 08 splits it: PR 0.1 (#545) adds `event-log.ts`, wires it in `emit` and exposes it on `window` in dev; PR 0.2 (#547) deletes `emitStatusUpdate` and moves its two call sites to `emit`.

## Verification

- Emitting a known sequence in a test and asserting `eventLog.entries()` matches, in order, with correct `seq` values.
- A production build containing no reference to `__roEventLog`, checked with `grep` over `ui/build`.
- Hashes in the exported JSON render as base64 strings.
