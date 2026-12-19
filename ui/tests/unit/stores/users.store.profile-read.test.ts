import { describe, it, expect, beforeEach, vi } from 'vitest';
import { Effect as E } from 'effect';
import { encode } from '@msgpack/msgpack';
import type { Link, Record as HcRecord } from '@holochain/client';
import { CacheServiceLive } from '$lib/utils/cache.svelte';
import {
  HolochainClientServiceTag,
  type HolochainClientService
} from '$lib/services/HolochainClientService.svelte';
import { UsersServiceTag, type UsersService } from '$lib/services/zomes/users.service';

vi.mock('$lib/stores/administration.store.svelte', () => ({
  default: { getLatestStatusForEntity: vi.fn() }
}));

import administrationStore from '$lib/stores/administration.store.svelte';
import { createUsersStore, type UsersStore } from '$lib/stores/users.store.svelte';

/**
 * **A read that was not answered is not "no profile".** After a restart a read can wait out
 * its 60 seconds with no peer answering. The store kept only a user or null, so every screen
 * offered Create Profile to a member who had one.
 */

const hash = new Uint8Array(39).fill(7);
const link = { target: hash } as unknown as Link;
const record = {
  signed_action: {
    hashed: {
      hash,
      content: { header: { timestamp: Date.now() * 1000 }, data: { type: 'Create' } }
    }
  },
  entry: {
    Present: {
      entry: encode({
        name: 'Pat Member',
        nickname: 'pat',
        user_type: 'advocate',
        email: 'p@e.org'
      })
    }
  }
} as unknown as HcRecord;

const noAnswer = () => E.fail(new Error('Request timed out in 60000 ms: call_zome') as never);

const getAgentUser = vi.fn();
const getLatestUserRecord = vi.fn();
const getAcceptedUsersLinks = vi.fn(() => E.succeed([]));
const getAppInfo = vi.fn();

describe('what is known of the member’s own profile', () => {
  let store: UsersStore;
  const refresh = () => E.runPromise(store.refreshCurrentUser()).catch(() => 'failed');

  beforeEach(async () => {
    getAgentUser.mockReset().mockReturnValue(E.succeed([link]));
    getLatestUserRecord.mockReset().mockReturnValue(E.succeed(record));
    getAppInfo.mockReset().mockResolvedValue({ agent_pub_key: hash });
    vi.mocked(administrationStore.getLatestStatusForEntity).mockReturnValue(
      E.succeed({ status_type: 'accepted' } as never)
    );
    store = await E.runPromise(
      createUsersStore().pipe(
        E.provideService(UsersServiceTag, {
          getAgentUser,
          getLatestUserRecord,
          getAcceptedUsersLinks
        } as unknown as UsersService),
        E.provide(CacheServiceLive),
        E.provideService(HolochainClientServiceTag, {
          getAppInfo
        } as unknown as HolochainClientService)
      )
    );
  });

  it('is unread before the first read', () => {
    expect(store.profileRead).toBe('unread');
  });

  it('is found when the profile is read', async () => {
    await refresh();
    expect(store.profileRead).toBe('found');
    expect(store.currentUser?.name).toBe('Pat Member');
  });

  it('is absent only when the network answers that there is none', async () => {
    getAgentUser.mockReturnValue(E.succeed([]));
    await refresh();
    expect(store.profileRead).toBe('absent');
  });

  it('is failed when the lookup is not answered', async () => {
    getAgentUser.mockReturnValue(noAnswer());
    await refresh();
    expect(store.profileRead).toBe('failed');
  });

  it('is failed when the app itself cannot say who the member is', async () => {
    getAppInfo.mockRejectedValue(new Error('socket closed'));
    await refresh();
    expect(store.profileRead).toBe('failed');
  });

  it('is failed, not absent, when the link is there but its record does not arrive', async () => {
    getLatestUserRecord.mockReturnValue(E.succeed(null));
    await refresh();
    expect(store.profileRead).toBe('failed');
  });

  it('is failed when the profile arrives but the member’s status does not', async () => {
    vi.mocked(administrationStore.getLatestStatusForEntity).mockReturnValue(noAnswer());
    await refresh();
    expect(store.profileRead).toBe('failed');
  });

  it('stays failed when another read in the store succeeds and clears the error', async () => {
    getAgentUser.mockReturnValue(noAnswer());
    await refresh();
    await E.runPromise(store.getAcceptedUsers());
    expect(store.error, 'the shared error is gone').toBeNull();
    expect(store.profileRead).toBe('failed');
  });

  it('goes from failed to found when a later read is answered', async () => {
    getAgentUser.mockReturnValueOnce(noAnswer());
    await refresh();
    await refresh();
    expect(store.profileRead).toBe('found');
  });

  it('keeps a profile it already holds when a later read fails', async () => {
    await refresh();
    getAgentUser.mockReturnValue(noAnswer());
    await refresh();
    expect(store.profileRead).toBe('found');
  });

  it('keeps an answered "no profile" when a later read fails, so the form stays', async () => {
    getAgentUser.mockReturnValueOnce(E.succeed([])).mockReturnValue(noAnswer());
    await refresh();
    await refresh();
    expect(store.profileRead).toBe('absent');
  });
});
