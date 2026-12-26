import { it, expect, vi } from 'vitest';
import { Effect as E } from 'effect';
import type { ActionHash } from '@holochain/client';
import { CacheServiceLive } from '$lib/utils/cache.svelte';
import {
  HolochainClientServiceTag,
  type HolochainClientService
} from '$lib/services/HolochainClientService.svelte';
import {
  AdministrationServiceTag,
  type AdministrationService
} from '$lib/services/zomes/administration.service';

/** **The administrators' members list keeps one order** (#610), as the members page does. */

vi.mock('$lib/stores/users.store.svelte', () => ({
  default: {
    getLatestUser: vi.fn((hash: ActionHash) =>
      E.succeed({
        name: ({ 1: 'Zoe', 2: 'amir', 3: 'Bea' } as Record<number, string>)[hash[0]],
        original_action_hash: hash,
        status: { status_type: 'accepted', created_at: 1_000 }
      })
    )
  }
}));
vi.mock('$lib/stores/organizations.store.svelte', () => ({ default: {} }));

import { createAdministrationStore } from '$lib/stores/administration.store.svelte';

const hashOf = (n: number): ActionHash => new Uint8Array(39).fill(n);

it('lists members by name on the first read and on every later one', async () => {
  let linkOrder = [1, 2, 3];
  const store = await E.runPromise(
    createAdministrationStore().pipe(
      E.provideService(AdministrationServiceTag, {
        getAllUsersLinks: vi.fn(() => E.succeed(linkOrder.map((n) => ({ target: hashOf(n) })))),
        getAllOrganizationsLinks: vi.fn(() => E.succeed([]))
      } as unknown as AdministrationService),
      E.provide(CacheServiceLive),
      E.provideService(HolochainClientServiceTag, {} as HolochainClientService)
    )
  );
  const names = () => store.allUsers.map((user) => user.name);

  await E.runPromise(store.fetchAllUsers());
  expect(names()).toEqual(['amir', 'Bea', 'Zoe']);

  linkOrder = [3, 1, 2];
  await E.runPromise(store.refreshLists());
  expect(names()).toEqual(['amir', 'Bea', 'Zoe']);
});
