import { encodeHashToBase64 } from '@holochain/client';
import { untrack } from 'svelte';
import type { ZomeName } from '$lib/services/HolochainClientService.svelte';
import type { StoreEvents } from './storeEvents';

/**
 * A dev-only record of every event that passes through the store event bus, and of the domain
 * zomes' signals (`signal-log.ts`).
 *
 * Ordering bugs across agents are the interesting ones, and `console.log` archaeology cannot
 * be exported. The log keeps the last {@link CAPACITY} events with a sequence number, a local
 * timestamp and where the change came from, and exports them as JSON with hashes rendered as
 * base64, so a failing session can be attached to a bug report.
 *
 * What a store event carries is cut down to its hashes before it is kept (#699): a payload can
 * be a member's whole profile, and a bug report is public. Signals arrive already summarised.
 *
 * It records only in a dev build. `import.meta.env.DEV` is replaced by a literal at build time,
 * so a production build drops both the recording and the `window` handle below.
 */

/** How it reached the log: a store said so, or a zome signalled it. */
export type EventOrigin = 'local' | 'signal';

/** A store event, or a signal under the name of the zome that sent it. */
export type LogEvent = keyof StoreEvents | `signal:${ZomeName}`;

export type LogEntry = {
  readonly seq: number;
  readonly at: number;
  readonly event: LogEvent;
  readonly payload: unknown;
  readonly origin: EventOrigin;
  /** Who emitted it, when the emitter says so: the status events name the store call behind them. */
  readonly source?: string;
};

const CAPACITY = 500;

/** Every kind of Holochain hash is 39 bytes, which a profile's picture never is. */
const HASH_LENGTH = 39;

/**
 * The payload with its shape and its hashes, and nothing else: no text, number, date or picture.
 * Fields to keep are not listed by name, so a field added to an entry later stays out by default.
 */
function hashesOnly(value: unknown, ancestors: readonly object[] = []): unknown {
  if (value instanceof Uint8Array) return value.length === HASH_LENGTH ? value : undefined;
  if (typeof value !== 'object' || value === null || ancestors.includes(value)) return undefined;
  const path = [...ancestors, value];
  if (Array.isArray(value)) {
    return value.map((item) => hashesOnly(item, path)).filter((item) => item !== undefined);
  }
  return Object.fromEntries(
    Object.entries(value)
      .map(([key, item]) => [key, hashesOnly(item, path)] as const)
      .filter(([, item]) => item !== undefined)
  );
}

/** Hashes are `Uint8Array`s, which `JSON.stringify` turns into a useless object. */
function replacer(_key: string, value: unknown): unknown {
  if (value instanceof Uint8Array) return encodeHashToBase64(value);
  if (typeof value === 'bigint') return value.toString();
  return value;
}

/**
 * {@link hashesOnly}, safe to call from an emit: untracked, so an effect that emits does not come
 * to depend on the payload, and never throwing, so the log cannot keep an event from its handlers.
 */
function hashesOf(payload: unknown): unknown {
  try {
    return untrack(() => hashesOnly(payload));
  } catch {
    return 'unreadable';
  }
}

class EventLog {
  private buffer: LogEntry[] = [];
  private seq = 0;

  record(event: LogEvent, payload: unknown, origin: EventOrigin = 'local', source?: string): void {
    if (!import.meta.env.DEV) return;
    const kept = origin === 'local' ? hashesOf(payload) : payload;
    this.buffer.push({ seq: this.seq++, at: Date.now(), event, payload: kept, origin, source });
    if (this.buffer.length > CAPACITY) this.buffer.shift();
  }

  entries(): readonly LogEntry[] {
    return this.buffer;
  }

  clear(): void {
    this.buffer = [];
    this.seq = 0;
  }

  /** The whole buffer as JSON, hashes as base64. */
  export(): string {
    return JSON.stringify(this.buffer, replacer, 2);
  }
}

export const eventLog = new EventLog();

/** Exposed for the browser console, where the log is used: `__roEventLog.export()`. */
if (import.meta.env.DEV && typeof window !== 'undefined') {
  (window as unknown as { __roEventLog?: EventLog }).__roEventLog = eventLog;
}
