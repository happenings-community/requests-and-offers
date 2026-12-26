import { describe, it, expect, beforeEach, vi } from 'vitest';
import { Effect as E } from 'effect';
import { encode } from '@msgpack/msgpack';
import type { ActionHash, Record as HcRecord } from '@holochain/client';
import { CacheServiceLive } from '$lib/utils/cache.svelte';
import {
  HolochainClientServiceTag,
  type HolochainClientService
} from '$lib/services/HolochainClientService.svelte';
import { UsersServiceTag, type UsersService } from '$lib/services/zomes/users.service';
import {
  AdministrationServiceTag,
  type AdministrationService
} from '$lib/services/zomes/administration.service';
import { createUsersStore, type UsersStore } from '$lib/stores/users.store.svelte';

/**
 * **The members list keeps one order** (#610).
 *
 * The network answers the links in no fixed order, and each member read went back to the
 * end of the list, so /users reshuffled while it loaded and at every later read.
 */

const hashOf = (n: number): ActionHash => new Uint8Array(39).fill(n);
const NAMES: Record<number, string> = { 1: 'Zoe', 2: 'amir', 3: 'Élise', 4: 'Bea' };

const recordOf = (hash: ActionHash, entry: unknown) =>
  ({
    signed_action: {
      hashed: {
        hash,
        content: { header: { timestamp: Date.now() * 1000 }, data: { type: 'Create' } }
      }
    },
    entry: { Present: { entry: encode(entry) } }
  }) as unknown as HcRecord;

let linkOrder: number[] = [];

const usersService = {
  getAcceptedUsersLinks: vi.fn(() => E.succeed(linkOrder.map((n) => ({ target: hashOf(n) })))),
  getLatestUserRecord: vi.fn((hash: ActionHash) =>
    E.succeed(
      recordOf(hash, {
        name: NAMES[hash[0]],
        nickname: 'n',
        user_type: 'advocate',
        email: 'n@e.org'
      })
    )
  )
} as unknown as UsersService;

const administrationService = {
  getLatestStatusRecordForEntity: vi.fn(() =>
    E.succeed(recordOf(hashOf(9), { status_type: 'accepted', reason: null, suspended_until: null }))
  )
} as unknown as AdministrationService;

const holochainClient = {
  callZome: vi.fn(),
  waitForConnection: vi.fn(() => Promise.resolve())
} as unknown as HolochainClientService;

describe('the order of the members list', () => {
  let store: UsersStore;
  const names = () => store.acceptedUsers.map((user) => user.name);
  const IN_ORDER = ['amir', 'Bea', 'Élise', 'Zoe'];

  beforeEach(async () => {
    store = await E.runPromise(
      createUsersStore().pipe(
        E.provideService(UsersServiceTag, usersService),
        E.provideService(AdministrationServiceTag, administrationService),
        E.provide(CacheServiceLive),
        E.provideService(HolochainClientServiceTag, holochainClient)
      )
    );
  });

  it('is by name, whatever order the network answers in', async () => {
    linkOrder = [1, 2, 3, 4];
    await E.runPromise(store.getAcceptedUsers());
    expect(names()).toEqual(IN_ORDER);
    linkOrder = [3, 1, 4, 2];
    await E.runPromise(store.getAcceptedUsers());
    expect(names()).toEqual(IN_ORDER);
  });

  it('holds while members are read one by one', async () => {
    const seen: string[][] = [];
    for (const n of [1, 2, 3, 4]) {
      await E.runPromise(store.getLatestUser(hashOf(n)));
      seen.push(names());
    }
    expect(seen).toEqual([
      ['Zoe'],
      ['amir', 'Zoe'],
      ['amir', 'Élise', 'Zoe'],
      ['amir', 'Bea', 'Élise', 'Zoe']
    ]);
  });

  it('does not move a member who is read again', async () => {
    linkOrder = [1, 2, 3, 4];
    await E.runPromise(store.getAcceptedUsers());
    await E.runPromise(store.getLatestUser(hashOf(2)));
    expect(names()).toEqual(IN_ORDER);
  });
});
