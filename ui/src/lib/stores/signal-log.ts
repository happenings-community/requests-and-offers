import { Either, ParseResult, Schema } from 'effect';
import type { HolochainClientService, ZomeName } from '$lib/services/HolochainClientService.svelte';
import { ZomeSignalSchema, type ZomeSignal } from '$lib/schemas/signals.schemas';
import { eventLog } from './event-log';

/**
 * Records the domain zomes' signals in the dev-only event log, and does nothing else (#629).
 *
 * This proves the contract between the zomes and the interface before a store depends on it:
 * no store reacts to these signals yet. They reach only the agent whose call committed.
 */

/** The zomes that signal from `post_commit`. `exchanges` and `misc` emit nothing. */
export const SIGNALLING_ZOMES = [
  'administration',
  'mediums_of_exchange',
  'offers',
  'requests',
  'service_types',
  'users_organizations'
] as const satisfies readonly ZomeName[];

/**
 * What the log keeps of a signal: what happened, to which kind of thing, and the action's hash.
 * Never the entry, which can be a member's profile, since an exported log goes into bug reports.
 * The store events in the same log are cut down to their hashes for the same reason (#699).
 */
const summary = (signal: ZomeSignal) => ({
  type: signal.type,
  subject:
    'link_type' in signal
      ? signal.link_type
      : 'app_entry' in signal
        ? signal.app_entry.type
        : signal.original_app_entry.type,
  action: signal.action.hashed.hash
});

/** Where a payload departs from the schema: paths only, since the messages quote the values. */
const mismatches = (error: ParseResult.ParseError): string[] => [
  ...new Set(
    ParseResult.ArrayFormatter.formatErrorSync(error).map(
      (issue) => issue.path.join('.') || '(root)'
    )
  )
];

/** Decode one signal and log it, or log where it could not be read. Never throws. */
export function recordZomeSignal(zome: ZomeName, payload: unknown): void {
  Either.match(Schema.decodeUnknownEither(ZomeSignalSchema)(payload), {
    onRight: (signal) => eventLog.record(`signal:${zome}`, summary(signal), 'signal'),
    onLeft: (error) =>
      eventLog.record(`signal:${zome}`, { type: 'Malformed', at: mismatches(error) }, 'signal')
  });
}

/** Start recording, in a dev build only. Returns what stops it. */
export function recordZomeSignals(
  client: Pick<HolochainClientService, 'onZomeSignal'>
): () => void {
  if (!import.meta.env.DEV) return () => {};
  const stops = SIGNALLING_ZOMES.map((zome) =>
    client.onZomeSignal(zome, (payload) => recordZomeSignal(zome, payload))
  );
  return () => stops.forEach((stop) => stop());
}
