import { describe, it, expect, vi, beforeEach } from 'vitest';

/**
 * **The reads behind a retirement** (Sam, 31 December): the author's notice counts what is
 * retired among the listing's own service type and mediums; the review list names each
 * retired item and titles each listing; and a removal goes through the listing's own
 * remove, with the moderator's reason. **To make these go red:** read the wrong status
 * function, drop the requests from the lists, or remove without the reason.
 */
const { calls, answers, removals } = vi.hoisted(() => ({
  calls: [] as [string, string, unknown][],
  answers: new Map<string, unknown>(),
  removals: [] as unknown[][]
}));

vi.mock('$lib/services/HolochainClientService.svelte', () => ({
  default: {
    waitForConnection: async () => undefined,
    callZome: async (zome: string, fn: string, payload: unknown) => {
      calls.push([zome, fn, payload]);
      const key = `${fn}:${payload instanceof Uint8Array ? payload[0] : ''}`;
      return answers.has(key) ? answers.get(key) : answers.get(fn);
    }
  }
}));

vi.mock('$lib/utils', () => ({
  decodeRecord: (record: { name?: string; title?: string }) => record
}));

vi.mock('$lib/utils/listing-removal', async () => {
  const { Effect } = await import('effect');
  return {
    changeListingStatus: (...args: unknown[]) => {
      removals.push(args);
      return Effect.void;
    }
  };
});

const hash = (n: number) => new Uint8Array([n, ...new Array(38).fill(0)]);

let retirement: typeof import('$lib/composables/domain/catalogue/useRetirement.svelte');

beforeEach(async () => {
  calls.length = 0;
  answers.clear();
  removals.length = 0;
  retirement = await import('$lib/composables/domain/catalogue/useRetirement.svelte');
});

describe('the author’s notice', () => {
  it('counts the retired mediums and asks about the service type', async () => {
    answers.set('get_service_type_status', 'approved');
    answers.set('get_medium_of_exchange_status:2', 'retired');
    answers.set('get_medium_of_exchange_status:3', 'approved');
    const notice = await retirement.listingRetirementNotice(hash(1), [hash(2), hash(3)]);
    expect(notice?.startsWith('A medium of exchange it names has been retired')).toBe(true);
    expect(calls.map(([, fn]) => fn)).toEqual([
      'get_service_type_status',
      'get_medium_of_exchange_status',
      'get_medium_of_exchange_status'
    ]);
  });

  it('is null when nothing is retired', async () => {
    answers.set('get_service_type_status', 'approved');
    answers.set('get_medium_of_exchange_status', 'approved');
    expect(await retirement.listingRetirementNotice(hash(1), [hash(2)])).toBeNull();
  });
});

describe('the review list', () => {
  beforeEach(() => {
    answers.set('get_listings_naming_retired_service_types', [
      { item: hash(10), retired_at: Date.UTC(2027, 0, 1) * 1000, offers: [hash(11)], requests: [] }
    ]);
    answers.set('get_listings_naming_retired_mediums_of_exchange', [
      { item: hash(20), retired_at: Date.UTC(2027, 0, 2) * 1000, offers: [], requests: [hash(21)] }
    ]);
    answers.set('get_latest_service_type_record', { name: 'Gardening' });
    answers.set('get_latest_medium_of_exchange_record', { name: 'Time bank hours' });
    answers.set('get_latest_offer_record', { title: 'Web design review' });
    answers.set('get_latest_request_record', { title: 'Garden help' });
  });

  it('names each retired item and titles its listings, with when the 14 days end', async () => {
    const groups = await retirement.retiredListings();
    expect(groups.map((g) => [g.kind, g.name, g.listings.map((l) => [l.kind, l.title])])).toEqual([
      ['Service type', 'Gardening', [['Offer', 'Web design review']]],
      ['Medium of exchange', 'Time bank hours', [['Request', 'Garden help']]]
    ]);
    expect(groups[0].graceEnds.toISOString()).toBe('2027-01-15T00:00:00.000Z');
  });

  it('collects every listing’s original for the My Listings notice', async () => {
    const ids = await retirement.retiredListingIds();
    expect(ids.size).toBe(2);
  });

  it('removes through the listing’s own remove, with the reason', async () => {
    const listing = { kind: 'Request' as const, hash: hash(21), title: 'Garden help' };
    await retirement.removeRetiredListing(listing, 'Names a retired medium');
    expect(removals).toEqual([['Request', 'remove', hash(21), 'Names a retired medium']]);
  });
});
