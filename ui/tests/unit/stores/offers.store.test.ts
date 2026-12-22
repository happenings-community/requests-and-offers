import { describe, it, expect, vi, beforeEach } from 'vitest';
import { Effect, pipe } from 'effect';
import { runEffect } from '$lib/utils/effect';
import { createOffersStore } from '$lib/stores/offers.store.svelte';
import type { OffersStore } from '$lib/stores/offers.store.svelte';
import { createTestOffer, createMockRecord } from '../test-helpers';
import { createTestContext } from '../../mocks/services.mock';
import type { OffersService } from '$lib/services/zomes/offers.service';
import { OffersServiceTag } from '$lib/services/zomes/offers.service';
import { CacheServiceLive } from '$lib/utils/cache.svelte';
import { actionHashToSchemaType } from '$lib/utils/type-bridges';
import { Effect as E } from 'effect';

// Mock the organizationsStore with a more comprehensive mock that won't try to call Holochain
vi.mock('$lib/stores/organizations.store.svelte', () => ({
  default: {
    getAcceptedOrganizations: vi.fn(() => E.succeed([])),
    // Add any other methods used by the offers.store
    organizations: []
  }
}));

// Mock the usersStore
vi.mock('$lib/stores/users.store.svelte', () => ({
  default: {
    getUserByAgentPubKey: vi.fn(() =>
      E.succeed({
        original_action_hash: new Uint8Array([1, 2, 3]),
        agent_pub_key: new Uint8Array([4, 5, 6]),
        resource: { name: 'Test User' }
      })
    ),
    currentUser: {
      original_action_hash: new Uint8Array([1, 2, 3]),
      agent_pub_key: new Uint8Array([4, 5, 6]),
      resource: { name: 'Test User' }
    }
  }
}));

vi.mock('$lib/stores/serviceTypes.store.svelte', () => ({
  default: {
    getServiceTypesForEntity: vi.fn(() => E.succeed([]))
  }
}));

describe('Offers Store', () => {
  let store: OffersStore;
  let mockOffersService: OffersService;
  let testContext: Awaited<ReturnType<typeof createTestContext>>;

  beforeEach(async () => {
    testContext = await createTestContext();

    // Get the mock service from the context
    mockOffersService = await Effect.runPromise(
      Effect.provide(OffersServiceTag, testContext.offersLayer)
    );

    // Create store instance using the Effect pattern with correct service dependencies
    store = await Effect.runPromise(
      createOffersStore().pipe(
        E.provideService(OffersServiceTag, mockOffersService),
        E.provide(CacheServiceLive)
      )
    );
  });

  it('should initialize with empty state', () => {
    expect(store.offers).toEqual([]);
    expect(store.error).toBeNull();
  });

  it('should create a offer', async () => {
    const newOffer = await createTestOffer();

    const effect = pipe(store.createOffer(newOffer));

    const result = await runEffect(effect);

    // The store converts the service type hash to its schema form.
    const expectedOffer = {
      ...newOffer,
      service_type_hash:
        typeof newOffer.service_type_hash === 'string'
          ? newOffer.service_type_hash
          : actionHashToSchemaType(newOffer.service_type_hash)
    };

    expect(mockOffersService.createOffer).toHaveBeenCalledWith(expectedOffer, undefined);
    expect(result).toBeDefined();
  });

  it('should update a offer', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;
    const updatedOffer = await createTestOffer();

    const effect = pipe(store.updateOffer(mockHash, mockHash, updatedOffer));

    const result = await runEffect(effect);
    expect(mockOffersService.updateOffer).toHaveBeenCalledWith(mockHash, mockHash, updatedOffer);
    expect(result).toBeDefined();
  });

  it('removes a offer, passing the reason on (ruling 51)', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;

    const effect = pipe(store.removeOffer(mockHash, 'duplicate'));

    await runEffect(effect);
    expect(mockOffersService.removeOffer).toHaveBeenCalledWith(mockHash, 'duplicate');
  });

  it('restores a offer', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;

    await runEffect(store.restoreOffer(mockHash, null));
    expect(mockOffersService.restoreOffer).toHaveBeenCalledWith(mockHash, null);
  });

  /**
   * Alpha 2 final dogfooding: once a offer is deleted, no revision of it can be read, so the
   * hREA store could not tell which proposals an edit had noted under another hash. The
   * chain is read before the delete and travels with the event.
   */
  it('reads the offer chain before removing it and hands it to the deleted event', async () => {
    const { storeEventBus } = await import('$lib/stores/storeEvents');
    const root = (await createMockRecord()).signed_action.hashed.hash;
    const latest = await createMockRecord();
    const latestHash = latest.signed_action.hashed.hash;
    // The latest revision updates the root.
    (latest.signed_action.hashed.content as unknown as { data: unknown }).data = {
      type: 'Update',
      original_action_address: root
    };
    const order: string[] = [];
    vi.spyOn(mockOffersService, 'getLatestOfferRecord').mockImplementation(() =>
      Effect.sync(() => {
        order.push('read');
        return latest;
      })
    );
    vi.spyOn(mockOffersService, 'removeOffer').mockImplementation(() =>
      Effect.sync(() => {
        order.push('remove');
        return latest;
      })
    );
    const seen: unknown[] = [];
    const off = storeEventBus.on('offer:deleted', (payload) => seen.push(payload));

    await runEffect(store.removeOffer(latestHash));
    off();

    expect(order).toEqual(['read', 'remove']);
    expect(seen).toEqual([{ offerHash: latestHash, chainHashes: [latestHash, root] }]);
  });

  it('should get all offers and update the store state', async () => {
    await runEffect(store.getActiveOffers());

    // Verify service was called
    expect(mockOffersService.getActiveOffersRecords).toHaveBeenCalledTimes(1);

    // Verify store was updated
    expect(store.activeOffers.length).toBe(1);
  });

  it('should get user offers', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;

    await runEffect(store.getUserOffers(mockHash));

    // Verify service was called
    expect(mockOffersService.getUserOffersRecords).toHaveBeenCalledTimes(1);
    expect(mockOffersService.getUserOffersRecords).toHaveBeenCalledWith(mockHash);

    // Verify store was updated
    expect(store.offers.length).toBe(1);
  });

  it('should get organization offers', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;

    await runEffect(store.getOrganizationOffers(mockHash));

    // Verify service was called
    expect(mockOffersService.getOrganizationOffersRecords).toHaveBeenCalledTimes(1);
    expect(mockOffersService.getOrganizationOffersRecords).toHaveBeenCalledWith(mockHash);

    // Verify store was updated
    expect(store.offers.length).toBe(1);
  });

  it('should get latest offer', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;

    await runEffect(store.getLatestOffer(mockHash));

    // Note: This will use the cache lookup, which in our mock returns a CacheNotFoundError
    // but the store handles this gracefully by returning null
  });

  /**
   * After an edit the latest record is a revision, with a hash of its own. getOffer kept
   * that hash as the listing's original, so whatever was done with it next (deleting,
   * reading it again, linking to it) was done to the revision.
   */
  it('keeps the hash it was asked for as the original when the latest is a revision', async () => {
    const root = (await createMockRecord()).signed_action.hashed.hash;
    const revision = await createMockRecord(await createTestOffer());
    vi.spyOn(mockOffersService, 'getLatestOfferRecord').mockReturnValue(Effect.succeed(revision));

    const offer = await runEffect(store.getOffer(root));

    expect(offer?.original_action_hash).toEqual(root);
    expect(offer?.previous_action_hash).toEqual(revision.signed_action.hashed.hash);
  });

  it('should handle errors gracefully', async () => {
    // Mock the service to throw an error - need to import and use the correct error type
    const { OfferError } = await import('$lib/services/zomes/offers.service');
    vi.spyOn(mockOffersService, 'getActiveOffersRecords').mockReturnValue(
      Effect.fail(new OfferError({ message: 'Test error' }))
    );

    try {
      // When
      await runEffect(store.getActiveOffers());
      expect(true).toBe(false); // Should not reach here
    } catch (error) {
      // Then
      expect(error).toBeInstanceOf(Error);
      expect((error as Error).message).toContain('Test error');
    }
  });

  it('should invalidate cache', async () => {
    // Just check that invalidateCache is a function and can be called
    expect(typeof store.invalidateCache).toBe('function');

    // Create a spy on cache.clear to ensure it's called
    const cacheClearSpy = vi.spyOn(store.cache, 'clear');

    // Call the invalidateCache method
    store.invalidateCache();

    // Verify the cache clear was called
    expect(cacheClearSpy).toHaveBeenCalledTimes(1);
  });

  describe('Tag-based Discovery', () => {
    it('should get offers by tag', async () => {
      const tag = 'design';

      await runEffect(store.getOffersByTag(tag));

      // Verify service was called
      expect(mockOffersService.getOffersByTag).toHaveBeenCalledWith(tag);

      // Verify store was updated (assuming mock returns 1 offer)
      expect(store.offers.length).toBe(1);
    });

    it('should handle empty results for tag search', async () => {
      const tag = 'nonexistent';

      // Mock the service to return empty array
      vi.spyOn(mockOffersService, 'getOffersByTag').mockReturnValue(Effect.succeed([]));

      await runEffect(store.getOffersByTag(tag));

      // Verify service was called
      expect(mockOffersService.getOffersByTag).toHaveBeenCalledWith(tag);

      // Verify store reflects empty results
      expect(store.offers.length).toBe(0);
    });

    it('should handle errors in tag-based search', async () => {
      const tag = 'design';
      const { OfferError } = await import('$lib/services/zomes/offers.service');

      // Mock the service to throw an error
      vi.spyOn(mockOffersService, 'getOffersByTag').mockReturnValue(
        Effect.fail(new OfferError({ message: 'Tag search failed' }))
      );

      try {
        await runEffect(store.getOffersByTag(tag));
        expect(true).toBe(false); // Should not reach here
      } catch (error) {
        expect(error).toBeInstanceOf(Error);
        expect((error as Error).message).toContain('Tag search failed');
      }
    });

    it('should process tag search results correctly', async () => {
      const tag = 'javascript';
      const mockRecord = await createMockRecord();

      // Mock the service to return specific records
      vi.spyOn(mockOffersService, 'getOffersByTag').mockReturnValue(Effect.succeed([mockRecord]));

      await runEffect(store.getOffersByTag(tag));

      // Verify service was called with correct tag
      expect(mockOffersService.getOffersByTag).toHaveBeenCalledWith(tag);

      // Verify the returned data is processed through the same pipeline
      expect(store.offers.length).toBeGreaterThan(0);
    });
  });

  // The store's lists are kept in step by createGenericCacheSyncHelper, which takes a
  // listing out of every list and files it back under the list named by its status.
  // The lists must be registered under the status values themselves ('Active',
  // 'Archived'): registered as 'active' and 'archived', nothing ever matched, and every
  // read that goes through the add path took the listing out of the active list for good.
  describe('a listing read again stays in the list its status names', () => {
    it('keeps an active offer in the active list when getMyListings reads it again', async () => {
      await runEffect(store.getActiveOffers());
      expect(store.activeOffers.length).toBe(1);

      const me = (await createMockRecord()).signed_action.hashed.hash;
      await runEffect(store.getMyListings(me));

      expect(store.activeOffers.length, 'reading my listings took it out of the active list').toBe(
        1
      );
      expect(store.offers.length, 'and it is still in the full list').toBe(1);
    });
  });
});
