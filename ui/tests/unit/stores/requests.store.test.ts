import { expect, describe, it, beforeEach, vi } from 'vitest';
import { Effect, pipe } from 'effect';
import { runEffect } from '$lib/utils/effect';
import { createRequestsStore, type RequestsStore } from '$lib/stores/requests.store.svelte';
import { createTestRequest, createMockRecord } from '../test-helpers';
import { createTestContext } from '../../mocks/services.mock';
import type { RequestsService } from '$lib/services/zomes/requests.service';
import { RequestsServiceTag } from '$lib/services/zomes/requests.service';
import { CacheServiceLive } from '$lib/utils/cache.svelte';
import {
  HolochainClientServiceTag,
  type HolochainClientService
} from '$lib/services/HolochainClientService.svelte';

// Mock the holochain client service
const createMockHolochainClientService = () =>
  ({
    appId: 'test-app',
    client: null,
    isConnected: true,
    isConnecting: false,
    connectClient: vi.fn(() => Promise.resolve()),
    waitForConnection: vi.fn(() => Promise.resolve()),
    getAppInfo: vi.fn(() => Promise.resolve({})),
    getPeerMetaInfo: vi.fn(() => Promise.resolve({})),
    callZome: vi.fn(),
    verifyConnection: vi.fn(() => Promise.resolve(true)),
    getNetworkSeed: vi.fn(() => Promise.resolve('test-seed')),
    getNetworkInfo: vi.fn(() => Promise.resolve({})),
    getNetworkPeers: vi.fn(() => Promise.resolve([]))
  }) as unknown as HolochainClientService;
import { actionHashToSchemaType } from '$lib/utils/type-bridges';
import { Effect as E } from 'effect';

// Mock the organizationsStore
vi.mock('$lib/stores/organizations.store.svelte', () => ({
  default: {
    getAcceptedOrganizations: vi.fn(() => E.succeed([])),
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

describe('Requests Store', () => {
  let store: RequestsStore;
  let mockRequestsService: RequestsService;
  let testContext: Awaited<ReturnType<typeof createTestContext>>;

  beforeEach(async () => {
    testContext = await createTestContext();

    // Get the mock service from the context
    mockRequestsService = await Effect.runPromise(
      Effect.provide(RequestsServiceTag, testContext.requestsLayer)
    );

    // Create store instance using the Effect pattern with correct service dependencies
    store = await Effect.runPromise(
      createRequestsStore().pipe(
        E.provideService(RequestsServiceTag, mockRequestsService),
        E.provide(CacheServiceLive),
        E.provideService(HolochainClientServiceTag, createMockHolochainClientService())
      )
    );
  });

  it('should initialize with empty state', () => {
    expect(store.requests).toEqual([]);
    expect(store.error).toBeNull();
  });

  it('should create a request', async () => {
    const newRequest = await createTestRequest();

    const effect = pipe(store.createRequest(newRequest));

    const result = await runEffect(effect);

    // The store converts Uint8Array service_type_hash to base64 strings using actionHashToString
    const expectedRequest = {
      ...newRequest,
      service_type_hash:
        typeof newRequest.service_type_hash === 'string'
          ? newRequest.service_type_hash
          : actionHashToSchemaType(newRequest.service_type_hash)
    };

    expect(mockRequestsService.createRequest).toHaveBeenCalledWith(expectedRequest, undefined);
    expect(result).toBeDefined();
  });

  it('should update a request', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;
    const updatedRequest = await createTestRequest();

    const effect = pipe(store.updateRequest(mockHash, mockHash, updatedRequest));

    const result = await runEffect(effect);
    expect(mockRequestsService.updateRequest).toHaveBeenCalledWith(
      mockHash,
      mockHash,
      updatedRequest
    );
    expect(result).toBeDefined();
  });

  it('removes a request, passing the reason on (ruling 51)', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;

    const effect = pipe(store.removeRequest(mockHash, 'duplicate'));

    await runEffect(effect);
    expect(mockRequestsService.removeRequest).toHaveBeenCalledWith(mockHash, 'duplicate');
  });

  it('restores a request', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;

    await runEffect(store.restoreRequest(mockHash, null));
    expect(mockRequestsService.restoreRequest).toHaveBeenCalledWith(mockHash, null);
  });

  /**
   * Alpha 2 final dogfooding: once a request is deleted, no revision of it can be read, so the
   * hREA store could not tell which proposals an edit had noted under another hash. The
   * chain is read before the delete and travels with the event.
   */
  it('reads the request chain before removing it and hands it to the deleted event', async () => {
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
    vi.spyOn(mockRequestsService, 'getLatestRequestRecord').mockImplementation(() =>
      Effect.sync(() => {
        order.push('read');
        return latest;
      })
    );
    vi.spyOn(mockRequestsService, 'removeRequest').mockImplementation(() =>
      Effect.sync(() => {
        order.push('remove');
        return latest;
      })
    );
    const seen: unknown[] = [];
    const off = storeEventBus.on('request:deleted', (payload) => seen.push(payload));

    await runEffect(store.removeRequest(latestHash));
    off();

    expect(order).toEqual(['read', 'remove']);
    expect(seen).toEqual([{ requestHash: latestHash, chainHashes: [latestHash, root] }]);
  });

  it('should get all requests and update the store state', async () => {
    await runEffect(store.getActiveRequests());

    // Verify service was called
    expect(mockRequestsService.getActiveRequestsRecords).toHaveBeenCalledTimes(1);

    // Verify store was updated
    expect(store.activeRequests.length).toBe(1);
  });

  it('should get user requests', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;

    await runEffect(store.getUserRequests(mockHash));

    // Verify service was called
    expect(mockRequestsService.getUserRequestsRecords).toHaveBeenCalledTimes(1);
    expect(mockRequestsService.getUserRequestsRecords).toHaveBeenCalledWith(mockHash);

    // Verify store was updated
    expect(store.requests.length).toBe(1);
  });

  it('should get organization requests', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;

    await runEffect(store.getOrganizationRequests(mockHash));

    // Verify service was called
    expect(mockRequestsService.getOrganizationRequestsRecords).toHaveBeenCalledTimes(1);
    expect(mockRequestsService.getOrganizationRequestsRecords).toHaveBeenCalledWith(mockHash);

    // Verify store was updated
    expect(store.requests.length).toBe(1);
  });

  /**
   * After an edit the latest record is a revision, with a hash of its own. getRequest
   * kept that hash as the listing's original, so whatever was done with it next
   * (deleting, reading it again, linking to it) was done to the revision.
   */
  it('keeps the hash it was asked for as the original when the latest is a revision', async () => {
    const root = (await createMockRecord()).signed_action.hashed.hash;
    const revision = await createMockRecord(await createTestRequest());
    vi.spyOn(mockRequestsService, 'getLatestRequestRecord').mockReturnValue(
      Effect.succeed(revision)
    );

    const request = await runEffect(store.getRequest(root));

    expect(request?.original_action_hash).toEqual(root);
    expect(request?.previous_action_hash).toEqual(revision.signed_action.hashed.hash);
  });

  it('should get latest request', async () => {
    const mockRecord = await createMockRecord();
    const mockHash = mockRecord.signed_action.hashed.hash;

    await runEffect(store.getLatestRequest(mockHash));

    // Note: This will use the cache lookup, which in our mock returns a CacheNotFoundError
    // but the store handles this gracefully by returning null
  });

  it('should handle errors gracefully', async () => {
    // Mock the service to throw an error
    const { RequestError } = await import('$lib/services/zomes/requests.service');
    vi.spyOn(mockRequestsService, 'getActiveRequestsRecords').mockReturnValue(
      Effect.fail(new RequestError({ message: 'Test error' }))
    );

    try {
      // When
      await runEffect(store.getActiveRequests());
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
    it('should get requests by tag', async () => {
      const tag = 'javascript';

      await runEffect(store.getRequestsByTag(tag));

      // Verify service was called
      expect(mockRequestsService.getRequestsByTag).toHaveBeenCalledWith(tag);

      // Verify store was updated (assuming mock returns 1 request)
      expect(store.requests.length).toBe(1);
    });

    it('should handle empty results for tag search', async () => {
      const tag = 'nonexistent';

      // Mock the service to return empty array
      vi.spyOn(mockRequestsService, 'getRequestsByTag').mockReturnValue(Effect.succeed([]));

      await runEffect(store.getRequestsByTag(tag));

      // Verify service was called
      expect(mockRequestsService.getRequestsByTag).toHaveBeenCalledWith(tag);

      // Verify store reflects empty results
      expect(store.requests.length).toBe(0);
    });

    it('should handle errors in tag-based search', async () => {
      const tag = 'javascript';
      const { RequestError } = await import('$lib/services/zomes/requests.service');

      // Mock the service to throw an error
      vi.spyOn(mockRequestsService, 'getRequestsByTag').mockReturnValue(
        Effect.fail(new RequestError({ message: 'Tag search failed' }))
      );

      try {
        await runEffect(store.getRequestsByTag(tag));
        expect(true).toBe(false); // Should not reach here
      } catch (error) {
        expect(error).toBeInstanceOf(Error);
        expect((error as Error).message).toContain('Tag search failed');
      }
    });

    it('should process tag search results correctly', async () => {
      const tag = 'react';
      const mockRecord = await createMockRecord();

      // Mock the service to return specific records
      vi.spyOn(mockRequestsService, 'getRequestsByTag').mockReturnValue(
        Effect.succeed([mockRecord])
      );

      await runEffect(store.getRequestsByTag(tag));

      // Verify service was called with correct tag
      expect(mockRequestsService.getRequestsByTag).toHaveBeenCalledWith(tag);

      // Verify the returned data is processed through the same pipeline
      expect(store.requests.length).toBeGreaterThan(0);
    });
  });

  // The store's lists are kept in step by createGenericCacheSyncHelper, which takes a
  // listing out of every list and files it back under the list named by its status.
  // The lists must be registered under the status values themselves ('Active',
  // 'Archived'): registered as 'active' and 'archived', nothing ever matched, and every
  // read that goes through the add path took the listing out of the active list for good.
  describe('a listing read again stays in the list its status names', () => {
    it('keeps an active request in the active list when getMyListings reads it again', async () => {
      await runEffect(store.getActiveRequests());
      expect(store.activeRequests.length).toBe(1);

      const me = (await createMockRecord()).signed_action.hashed.hash;
      await runEffect(store.getMyListings(me));

      expect(
        store.activeRequests.length,
        'reading my listings took it out of the active list'
      ).toBe(1);
      expect(store.requests.length, 'and it is still in the full list').toBe(1);
    });
  });
});
