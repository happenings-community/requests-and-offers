import { describe, it, expect, vi } from 'vitest';
import { Effect as E } from 'effect';
import { CacheServiceLive } from '$lib/utils/cache.svelte';
import {
  HolochainClientServiceTag,
  type HolochainClientService
} from '$lib/services/HolochainClientService.svelte';
import {
  AdministrationServiceTag,
  type AdministrationService
} from '$lib/services/zomes/administration.service';
import { ZOME_READ_CONCURRENCY } from '$lib/utils/effect';

/**
 * **The administrator lists read their records a few at a time, in the order of their
 * links** (#635). Later links answer first; one fails and one is not found.
 */

const COUNT = vi.hoisted(() => 19);
const reads = vi.hoisted(() => ({ inFlight: 0, most: 0 }));

const slowRead = vi.hoisted(() => async () => {
  const { Effect } = await import('effect');
  return (hash: Uint8Array) =>
    Effect.suspend(() => {
      const n = hash[0];
      reads.most = Math.max(reads.most, ++reads.inFlight);
      return Effect.sleep(`${20 - n} millis`).pipe(
        Effect.flatMap(() => {
          reads.inFlight--;
          if (n === 3) return Effect.fail(new Error('no answer'));
          return Effect.succeed(n === 5 ? null : { name: `${n}`, original_action_hash: hash });
        })
      );
    });
});

vi.mock('$lib/stores/users.store.svelte', async () => ({
  default: { getLatestUser: await slowRead() }
}));
vi.mock('$lib/stores/organizations.store.svelte', async () => ({
  default: { getLatestOrganization: await slowRead() }
}));

import { createAdministrationStore } from '$lib/stores/administration.store.svelte';

const links = Array.from({ length: COUNT }, (_, i) => ({
  target: new Uint8Array(39).fill(i + 1)
}));
const found = links.map((_, i) => `${i + 1}`).filter((name) => name !== '3' && name !== '5');

const makeStore = () =>
  E.runPromise(
    createAdministrationStore().pipe(
      E.provideService(AdministrationServiceTag, {
        getAllUsersLinks: () => E.succeed(links),
        getAllOrganizationsLinks: () => E.succeed(links)
      } as unknown as AdministrationService),
      E.provide(CacheServiceLive),
      E.provideService(HolochainClientServiceTag, {} as HolochainClientService)
    )
  );

describe.each(['fetchAllUsers', 'fetchAllOrganizations'] as const)('%s', (fetch) => {
  it('reads together, no more than the bound, in link order, without the unread ones', async () => {
    const store = await makeStore();
    reads.most = 0;

    const read = store[fetch]() as E.Effect<{ name?: string }[], unknown>;
    const list = await E.runPromise(read);

    expect(reads.most).toBe(ZOME_READ_CONCURRENCY);
    expect(list.map((item) => item.name)).toEqual(found);
  });
});
