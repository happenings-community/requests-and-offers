import { describe, it, expect, vi, beforeEach } from 'vitest';
import { Effect } from 'effect';

/**
 * **Removing and restoring a listing** (ruling 51). A reason is required from anyone but
 * the creator, an empty one counts as none, and each action reaches the store for its own
 * kind of listing. **To make these go red:** make the reason optional for a moderator,
 * keep whitespace as a reason, or send an offer's removal to the requests store.
 */
const { calls } = vi.hoisted(() => ({ calls: [] as unknown[][] }));

vi.mock('$lib/stores/offers.store.svelte', () => ({
  default: {
    removeOffer: (...args: unknown[]) => (calls.push(['removeOffer', ...args]), Effect.void),
    restoreOffer: (...args: unknown[]) => (calls.push(['restoreOffer', ...args]), Effect.void),
    getUserRemovedOffers: (...args: unknown[]) => (
      calls.push(['getUserRemovedOffers', ...args]),
      Effect.succeed(['o'])
    )
  }
}));
vi.mock('$lib/stores/requests.store.svelte', () => ({
  default: {
    removeRequest: (...args: unknown[]) => (calls.push(['removeRequest', ...args]), Effect.void),
    restoreRequest: (...args: unknown[]) => (calls.push(['restoreRequest', ...args]), Effect.void),
    getUserRemovedRequests: (...args: unknown[]) => (
      calls.push(['getUserRemovedRequests', ...args]),
      Effect.succeed(['r'])
    )
  }
}));

import {
  listingStatusPrompt,
  reasonFrom,
  changeListingStatus,
  removedListingsOf
} from '$lib/utils/listing-removal';

const hash = new Uint8Array([1, 2, 3]);

beforeEach(() => {
  calls.length = 0;
});

describe('listing removal', () => {
  it('asks a moderator for a reason, and makes it optional for the creator', () => {
    const moderator = listingStatusPrompt('offer', 'remove', false);
    expect(moderator.inputs[0]).toMatchObject({ name: 'reason', label: 'Reason', required: true });
    expect(moderator.message).toContain('Remove this offer?');
    const creator = listingStatusPrompt('request', 'restore', true);
    expect(creator.inputs[0]).toMatchObject({ label: 'Reason (optional)', required: false });
    expect(creator.message).toBe('Restore this request to active?');
  });

  it('reads a reason trimmed, and an empty one as none', () => {
    const form = (value: string) => {
      const data = new FormData();
      data.set('reason', value);
      return data;
    };
    expect(reasonFrom(form('  Duplicate listing  '))).toBe('Duplicate listing');
    expect(reasonFrom(form('   '))).toBeNull();
    expect(reasonFrom(undefined)).toBeNull();
  });

  it.each([
    ['Offer', 'remove', 'removeOffer'],
    ['Offer', 'restore', 'restoreOffer'],
    ['Request', 'remove', 'removeRequest'],
    ['Request', 'restore', 'restoreRequest']
  ] as const)('sends %s %s to %s', async (kind, action, method) => {
    await Effect.runPromise(changeListingStatus(kind, action, hash, 'why'));
    expect(calls).toEqual([[method, hash, 'why']]);
  });

  it('reads a member’s removed requests and offers together', async () => {
    expect(await Effect.runPromise(removedListingsOf(hash))).toEqual([['r'], ['o']]);
  });
});
