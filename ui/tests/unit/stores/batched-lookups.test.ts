import { describe, it, expect, beforeEach } from 'vitest';
import { Effect as E } from 'effect';
import { encode } from '@msgpack/msgpack';
import type { Record as HcRecord } from '@holochain/client';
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
import {
  OrganizationsServiceTag,
  type OrganizationsService
} from '$lib/services/zomes/organizations.service';
import { createUsersStore, type UsersStore } from '$lib/stores/users.store.svelte';
import {
  createOrganizationsStore,
  type OrganizationsStore
} from '$lib/stores/organizations.store.svelte';
import { ZOME_READ_CONCURRENCY } from '$lib/utils/effect';

/**
 * **A list reads its records a few at a time, and keeps the order of its links** (#635).
 *
 * The stand-in service answers later links first, so any result that follows the order of
 * the answers instead of the links fails here.
 */

const COUNT = ZOME_READ_CONCURRENCY * 2 + 3;
const MISSING = 5;

const hashOf = (n: number) => new Uint8Array(39).fill(n);
const numbers = Array.from({ length: COUNT }, (_, i) => i + 1);
const links = numbers.map((n) => ({ target: hashOf(n) }));
const found = numbers.filter((n) => n !== MISSING).map((n) => `member ${n}`);

const recordOf = (hash: Uint8Array, entry: unknown) =>
  ({
    signed_action: {
      hashed: { hash, content: { header: { timestamp: 1_000_000 }, data: { type: 'Create' } } }
    },
    entry: { Present: { entry: encode(entry) } }
  }) as unknown as HcRecord;

let failing: number | undefined;
let inFlight = 0;
let mostInFlight = 0;

const slowRecord = (hash: Uint8Array) =>
  E.suspend(() => {
    const n = hash[0];
    mostInFlight = Math.max(mostInFlight, ++inFlight);
    return E.sleep(`${COUNT - n + 1} millis`).pipe(
      E.flatMap(() => {
        inFlight--;
        if (n === failing) return E.fail(new Error('no answer'));
        return E.succeed(n === MISSING ? null : recordOf(hash, { name: `member ${n}`, urls: [] }));
      })
    );
  });

const administrationService = {
  getLatestStatusRecordForEntity: () =>
    E.succeed(recordOf(hashOf(200), { status_type: 'accepted' }))
} as unknown as AdministrationService;

const holochainClient = {
  waitForConnection: () => Promise.resolve()
} as unknown as HolochainClientService;

const names = (list: { name: string }[]) => list.map((item) => item.name);

beforeEach(() => {
  failing = undefined;
  inFlight = 0;
  mostInFlight = 0;
});

describe('the members list', () => {
  let store: UsersStore;

  beforeEach(async () => {
    store = await E.runPromise(
      createUsersStore().pipe(
        E.provideService(UsersServiceTag, {
          getAcceptedUsersLinks: () => E.succeed(links),
          getLatestUserRecord: slowRecord
        } as unknown as UsersService),
        E.provideService(AdministrationServiceTag, administrationService),
        E.provide(CacheServiceLive),
        E.provideService(HolochainClientServiceTag, holochainClient)
      )
    );
  });

  it('reads members together, no more than the bound, in link order, without the missing one', async () => {
    const users = await E.runPromise(store.getAcceptedUsers());

    expect(mostInFlight).toBe(ZOME_READ_CONCURRENCY);
    expect(names(users)).toEqual(found);
    expect(names(store.acceptedUsers)).toEqual(found);
  });

  it('reads members by hash together, in the order asked for', async () => {
    const users = await E.runPromise(store.getUsersByActionHashes(links.map((l) => l.target)));

    expect(mostInFlight).toBe(ZOME_READ_CONCURRENCY);
    expect(names(users)).toEqual(found);
  });

  it.each([
    ['the members list', () => store.getAcceptedUsers()],
    ['members by hash', () => store.getUsersByActionHashes(links.map((l) => l.target))]
  ])('%s fails when one read fails, and stops loading', async (_name, read) => {
    failing = 3;

    const result = await E.runPromise(E.either(read() as E.Effect<unknown, Error>));

    expect(result._tag).toBe('Left');
    expect(store.loading).toBe(false);
  });

  it('keeps each member in place when the whole list is read again, answers in any order', async () => {
    await E.runPromise(store.getAcceptedUsers());

    // The Admin menu's minute read: every member again, through getLatestUser.
    await E.runPromise(
      E.all(
        links.map((l) => store.getLatestUser(l.target)),
        { concurrency: 'unbounded' }
      )
    );

    expect(names(store.acceptedUsers)).toEqual(found);
  });
});

describe('the accepted organizations list', () => {
  let store: OrganizationsStore;

  beforeEach(async () => {
    const noLinks = () => E.succeed([]);
    store = await E.runPromise(
      createOrganizationsStore().pipe(
        E.provideService(OrganizationsServiceTag, {
          getAcceptedOrganizationsLinks: () => E.succeed(links.slice(0, 3)),
          getLatestOrganizationRecord: slowRecord,
          getOrganizationMembersLinks: noLinks,
          getOrganizationCoordinatorsLinks: noLinks,
          getOrganizationContactsLinks: noLinks
        } as unknown as OrganizationsService),
        E.provideService(AdministrationServiceTag, administrationService),
        E.provide(CacheServiceLive),
        E.provideService(HolochainClientServiceTag, holochainClient)
      )
    );
  });

  it('keeps each organization in place when read again, answers in any order', async () => {
    await E.runPromise(store.getAcceptedOrganizations());
    const before = names(store.acceptedOrganizations);

    await E.runPromise(
      E.all(
        links.slice(0, 3).map((l) => store.getLatestOrganization(l.target)),
        { concurrency: 'unbounded' }
      )
    );

    expect(before).toEqual(['member 1', 'member 2', 'member 3']);
    expect(names(store.acceptedOrganizations)).toEqual(before);
  });
});
