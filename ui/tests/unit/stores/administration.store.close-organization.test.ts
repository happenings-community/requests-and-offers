import { describe, it, expect, vi } from 'vitest';
import { Effect as E, Layer } from 'effect';
import type { Record as HcRecord } from '@holochain/client';
import { encode } from '@msgpack/msgpack';
import { CacheServiceLive } from '$lib/utils/cache.svelte';
import {
  HolochainClientServiceTag,
  type HolochainClientService
} from '$lib/services/HolochainClientService.svelte';
import {
  AdministrationServiceLive,
  AdministrationServiceTag,
  type AdministrationService
} from '$lib/services/zomes/administration.service';

/**
 * **A coordinator closes their organisation** (ruling 60, stewarding step 4). The page's
 * Close button runs `administrationStore.closeOrganization`, which goes to the
 * administration zome's `close_organization` with the organisation's hash and nothing
 * else: the zome works out the coordinator's Dissolve grant. A refusal reaches the page as
 * an administration error, which it shows as "Failed to close the organisation".
 * **To make these go red:** call another zome function, send more than the hash, or let a
 * refusal through unwrapped.
 */

vi.mock('$lib/stores/users.store.svelte', () => ({ default: {} }));
vi.mock('$lib/stores/organizations.store.svelte', () => ({ default: {} }));

import { createAdministrationStore } from '$lib/stores/administration.store.svelte';

const orgHash = new Uint8Array(39).fill(6);
const closed = {
  signed_action: {
    hashed: { hash: new Uint8Array(39).fill(9), content: { timestamp: 0 } }
  },
  entry: {
    Present: { entry: encode({ status_type: 'archived', reason: null, suspended_until: null }) }
  }
} as unknown as HcRecord;

describe('closing an organisation', () => {
  it('calls close_organization with the organisation’s hash alone', async () => {
    const callZome = vi.fn(async () => closed);
    const client = {
      waitForConnection: async () => undefined,
      callZome
    } as unknown as HolochainClientService;
    const record = await E.runPromise(
      E.gen(function* () {
        const service = yield* AdministrationServiceTag;
        return yield* service.closeOrganization(orgHash);
      }).pipe(
        E.provide(AdministrationServiceLive),
        E.provide(Layer.succeed(HolochainClientServiceTag, client))
      )
    );
    expect(record).toBe(closed);
    expect(callZome).toHaveBeenCalledTimes(1);
    expect(callZome.mock.calls[0].slice(0, 3)).toEqual([
      'administration',
      'close_organization',
      orgHash
    ]);
  });

  it('runs through the store, and a refusal comes back as an administration error', async () => {
    const closeOrganization = vi.fn(() => E.succeed(closed));
    const store = await E.runPromise(
      createAdministrationStore().pipe(
        E.provideService(AdministrationServiceTag, {
          closeOrganization
        } as unknown as AdministrationService),
        E.provide(CacheServiceLive),
        E.provideService(HolochainClientServiceTag, {} as HolochainClientService)
      )
    );
    expect(await E.runPromise(store.closeOrganization(orgHash))).toBe(closed);
    expect(closeOrganization).toHaveBeenCalledWith(orgHash);

    closeOrganization.mockImplementation(
      () => E.fail(new Error('This organisation is already closed')) as never
    );
    const failure = await E.runPromise(E.flip(store.closeOrganization(orgHash)));
    expect(failure.constructor.name).toBe('AdministrationError');
    expect(String(failure.message)).toContain('already closed');
  });
});
