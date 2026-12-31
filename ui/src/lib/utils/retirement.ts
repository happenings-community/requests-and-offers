import type { ActionHash } from '@holochain/client';

/**
 * Retiring a service type or medium of exchange spreads to the listings that name it
 * (Sam, 31 December). The listings stay, and can still be edited; they take no new
 * proposals. Their authors are told, and given this long to archive them before an
 * administrator or steward is expected to remove them. An administrator may remove one
 * earlier, with a reason. The zome holds the same figure (`RETIREMENT_GRACE_DAYS`).
 */
export const RETIREMENT_GRACE_DAYS = 14;

const DAY_MS = 24 * 60 * 60 * 1000;

/** A retired item, when it was retired (microseconds), and the active listings naming it. */
export type RetiredItemListings = {
  item: ActionHash;
  retired_at: number;
  offers: ActionHash[];
  requests: ActionHash[];
};

/** When the grace period after a retirement ends. */
export function graceEndsAt(retiredAtMicros: number): Date {
  return new Date(retiredAtMicros / 1000 + RETIREMENT_GRACE_DAYS * DAY_MS);
}

/**
 * What a listing's author is told when its service type, or a medium it names, has been
 * retired; null when neither. A listing's service type and mediums never change, so the
 * way on is to archive it and, if they still want to, post a new one.
 */
export function retirementNotice(
  serviceTypeRetired: boolean,
  retiredMediums: number
): string | null {
  if (!serviceTypeRetired && retiredMediums === 0) return null;
  const what = serviceTypeRetired
    ? retiredMediums > 0
      ? 'Its service type and a medium of exchange it names have been retired'
      : 'Its service type has been retired'
    : retiredMediums > 1
      ? 'Mediums of exchange it names have been retired'
      : 'A medium of exchange it names has been retired';
  const effect = serviceTypeRetired
    ? 'so it takes no new proposals'
    : 'so no new proposal can be settled in them';
  return `${what}, ${effect}. A listing's service type and mediums can't be changed: archive it, and post a new listing if you still want to. After ${RETIREMENT_GRACE_DAYS} days an administrator may remove it.`;
}
