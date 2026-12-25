import type { ActionHash } from '@holochain/client';
import { decode } from '@msgpack/msgpack';
import { Effect as E, pipe } from 'effect';
import type { AdministrationService } from '$lib/services/zomes/administration.service';
import { AdministrationError } from '$lib/errors/administration.errors';
import type { UIStatus } from '$lib/types/ui';
import type { AdministrationEntity, StatusInDHT } from '$lib/types/holochain';
import { decodedSuspensionEnd, remainingMs } from '$lib/utils/suspension';

/**
 * **An entity's latest status, read through the administration service.**
 *
 * The users and organizations stores read a member's or an organization's status, and the
 * administration store reads users and organizations: the stores imported each other, two
 * cycles (`documentation/architecture/frontend-refactoring/03-store-import-boundary.md`).
 * The read holds no store state, only a zome call and a decode, so it lives here, over the
 * service, and each store reaches it through the service graph rather than through another
 * store. The administration store's `getLatestStatusForEntity` is this function.
 */

/** The error context of a failed status read, as the administration store has always given it. */
export const GET_STATUS_CONTEXT = 'Failed to get status';

type HolochainEntry = {
  Present: {
    entry: Uint8Array;
  };
};

/**
 * How long a suspension had left when its status revision was written, in milliseconds.
 * Both are Holochain timestamps, in microseconds: the end and the revision's action. The
 * text end this replaced was read as milliseconds and the action's microseconds taken from
 * it, so the history always showed no time left.
 */
const calculateDuration = (
  suspendedUntil?: number | null,
  timestamp?: number
): number | undefined => remainingMs(suspendedUntil, timestamp);

/**
 * Converts StatusInDHT to UIStatus
 * @param status - The status to convert
 * @param timestamp - The current timestamp
 * @param original_action_hash - The original action hash of the status record
 * @param previous_action_hash - The previous action hash of the status record
 * @returns The converted UIStatus
 */
export const convertToUIStatus = (
  status: StatusInDHT,
  timestamp?: number,
  original_action_hash?: ActionHash,
  previous_action_hash?: ActionHash
): UIStatus => ({
  status_type: status.status_type,
  reason: status.reason,
  suspended_until: status.suspended_until,
  duration: timestamp ? calculateDuration(status.suspended_until, timestamp) : undefined,
  // When this status revision was written, in milliseconds (the action timestamp is in
  // microseconds). The admin queue compares it with the profile's last edit (#331).
  created_at: timestamp ? Math.floor(timestamp / 1000) : undefined,
  original_action_hash: original_action_hash!,
  previous_action_hash: previous_action_hash ?? original_action_hash!
});

/** The latest status of an entity, or `null` when it has none. */
export const readLatestStatusForEntity = (
  administrationService: Pick<AdministrationService, 'getLatestStatusRecordForEntity'>,
  entity_original_action_hash: ActionHash,
  entity_type: AdministrationEntity
): E.Effect<UIStatus | null, AdministrationError> =>
  pipe(
    administrationService.getLatestStatusRecordForEntity({
      entity: entity_type,
      entity_original_action_hash
    }),
    E.map((record) => {
      if (!record) return null;
      const raw = decode((record.entry as HolochainEntry).Present.entry) as StatusInDHT;
      // The end through the same reader as every other path: an integer, or none.
      const decodedStatus: StatusInDHT = {
        ...raw,
        suspended_until: decodedSuspensionEnd(raw.suspended_until)
      };
      const action = record.signed_action.hashed.content;
      // For status updates: previous_action_hash should be the current status action hash
      // This is the action hash of the status entry that would be updated
      const currentStatusActionHash = record.signed_action.hashed.hash;

      return convertToUIStatus(
        decodedStatus,
        action.header.timestamp,
        currentStatusActionHash, // This is the "original" action hash for this status
        currentStatusActionHash // This is also the "previous" action hash for updates
      );
    }),
    E.catchAll((error) => E.fail(AdministrationError.fromError(error, GET_STATUS_CONTEXT)))
  );
