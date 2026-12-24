import { describe, it, expect, beforeEach, afterAll, vi } from 'vitest';
import { Effect as E } from 'effect';
import type { OrganizationInDHT } from '$lib/types/holochain';
import type { OrganizationsService } from '$lib/services/zomes/organizations.service';
import { OrganizationError } from '$lib/errors/organizations.errors';
import { testOrganizations } from '../fixtures/organizations';
import type { Record as HcRecord } from '@holochain/client';
import { CacheServiceLive } from '$lib/utils/cache.svelte';
import {
  HolochainClientServiceTag,
  type HolochainClientService
} from '$lib/services/HolochainClientService.svelte';
import { encode } from '@msgpack/msgpack';

import {
  AdministrationServiceTag,
  type AdministrationService
} from '$lib/services/zomes/administration.service';
import { createOrganizationsStore } from '$lib/stores/organizations.store.svelte';
import type { OrganizationsStore } from '$lib/stores/organizations.store.svelte';
import { OrganizationsServiceTag } from '$lib/services/zomes/organizations.service';

/**
 * Creates a properly msgpack-encoded mock Holochain record from an organization entry.
 * The store's createUIEntityFromRecord uses msgpack decode, so entries must be encoded.
 */
const createMockRecord = (
  org: OrganizationInDHT & { original_action_hash?: unknown },
  actionHash: Uint8Array
): HcRecord => {
  // Only encode the DHT fields (not UI-only fields like original_action_hash, status, etc.)
  const dhtEntry: OrganizationInDHT = {
    name: org.name,
    description: org.description,
    full_legal_name: org.full_legal_name,
    email: org.email,
    urls: org.urls || [],
    location: org.location
  };

  return {
    signed_action: {
      hashed: {
        hash: actionHash,
        content: { header: { timestamp: Date.now() * 1000 }, data: { type: 'Create' } }
      }
    },
    entry: {
      Present: {
        entry: encode(dhtEntry)
      }
    }
  } as unknown as HcRecord;
};

// The organizations store reads an organization's status through the administration service
// (Phase 1, PR 1.7): the stand-in answers with a status record, accepted unless a test says.
const statusRecord = (status_type: string) =>
  ({
    signed_action: {
      hashed: {
        hash: new Uint8Array(39).fill(9),
        content: { header: { timestamp: Date.now() * 1000 }, data: { type: 'Create' } }
      }
    },
    entry: { Present: { entry: encode({ status_type, reason: null, suspended_until: null }) } }
  }) as unknown as HcRecord;

const mockAdministrationService = {
  getLatestStatusRecordForEntity: vi.fn().mockReturnValue(E.succeed(statusRecord('accepted')))
} as unknown as AdministrationService;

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

// Mock the organization service
const mockOrganizationService: OrganizationsService = {
  getAllOrganizationsLinks: vi.fn(),
  getLatestOrganizationRecord: vi.fn(),
  createOrganization: vi.fn(),
  updateOrganization: vi.fn(),
  deleteOrganization: vi.fn(),
  getOrganizationMembersLinks: vi.fn(),
  getOrganizationCoordinatorsLinks: vi.fn(),
  addOrganizationMember: vi.fn(),
  addOrganizationCoordinator: vi.fn(),
  removeOrganizationMember: vi.fn(),
  removeOrganizationCoordinator: vi.fn(),
  leaveOrganization: vi.fn(),
  getOrganizationStatusLink: vi.fn(),
  getAcceptedOrganizationsLinks: vi.fn(),
  getUserOrganizationsLinks: vi.fn(),
  isOrganizationCoordinator: vi.fn(),
  getOrganizationContactsLinks: vi.fn(),
  setOrganizationContact: vi.fn(),
  removeOrganizationContact: vi.fn()
};

describe('OrganizationsStore', () => {
  let store: OrganizationsStore;

  // Helper function to create a store with mocked services
  const createStore = async (): Promise<OrganizationsStore> => {
    return await E.runPromise(
      createOrganizationsStore().pipe(
        E.provideService(OrganizationsServiceTag, mockOrganizationService),
        E.provideService(AdministrationServiceTag, mockAdministrationService),
        E.provide(CacheServiceLive),
        E.provideService(HolochainClientServiceTag, createMockHolochainClientService())
      )
    );
  };

  beforeEach(async () => {
    vi.clearAllMocks();
    // Create store instance with mocked services
    store = await createStore();
  });

  describe('Initial State', () => {
    it('should initialize with empty acceptedOrganizations', () => {
      expect(store.acceptedOrganizations).toEqual([]);
    });

    it('should initialize with loading false', () => {
      expect(store.loading).toBe(false);
    });

    it('should initialize with no error', () => {
      expect(store.error).toBe(null);
    });
  });

  describe('getAcceptedOrganizations', () => {
    it('should fetch organizations successfully', async () => {
      const actionHash = testOrganizations.main.original_action_hash;
      const mockLinks = [{ target: actionHash }];

      const mockRecord = createMockRecord(testOrganizations.main, actionHash);

      vi.mocked(mockOrganizationService.getAcceptedOrganizationsLinks).mockReturnValue(
        E.succeed(mockLinks as never)
      );

      vi.mocked(mockOrganizationService.getLatestOrganizationRecord).mockReturnValue(
        E.succeed(mockRecord)
      );

      vi.mocked(mockOrganizationService.getOrganizationMembersLinks).mockReturnValue(E.succeed([]));

      vi.mocked(mockOrganizationService.getOrganizationCoordinatorsLinks).mockReturnValue(
        E.succeed([])
      );

      vi.mocked(mockOrganizationService.getOrganizationContactsLinks).mockReturnValue(
        E.succeed([])
      );

      const result = await E.runPromise(store.getAcceptedOrganizations());

      expect(result).toHaveLength(1);
      expect(result[0]).toMatchObject({
        name: testOrganizations.main.name,
        description: testOrganizations.main.description,
        full_legal_name: testOrganizations.main.full_legal_name,
        email: testOrganizations.main.email
      });
    });

    it('should handle fetch errors gracefully', async () => {
      const error = new OrganizationError({
        message: 'Fetch failed',
        context: 'test error'
      });
      vi.mocked(mockOrganizationService.getAcceptedOrganizationsLinks).mockReturnValue(
        E.fail(error)
      );

      try {
        await E.runPromise(store.getAcceptedOrganizations());
      } catch (e) {
        expect(e).toBeInstanceOf(Error);
      }
    });
  });

  describe('getLatestOrganization - Update action hash regression (#113)', () => {
    it('should use original_action_address when record is an Update action', async () => {
      // Regression test for: when an org is updated, navigating via the update-hash URL
      // caused getOrganizationMembersLinks to be called with the update hash instead of the
      // original creation hash, returning empty members.
      const originalHash = new Uint8Array(39).fill(1); // simulated creation hash
      const updateHash = new Uint8Array(39).fill(2); // simulated update hash
      const memberHash = new Uint8Array(39).fill(3); // simulated member hash

      // Simulate an Update record (data carries type + original_action_address)
      const updateRecord = {
        ...createMockRecord(testOrganizations.main, updateHash),
        signed_action: {
          hashed: {
            hash: updateHash,
            content: {
              header: { timestamp: Date.now() * 1000 },
              data: {
                type: 'Update',
                original_action_address: originalHash // points back to creation hash
              }
            }
          }
        }
      };

      vi.mocked(mockOrganizationService.getLatestOrganizationRecord).mockReturnValue(
        E.succeed(updateRecord as never)
      );

      // Members are anchored to originalHash — only return them when called with originalHash
      vi.mocked(mockOrganizationService.getOrganizationMembersLinks).mockImplementation((hash) =>
        new Uint8Array(hash).every((b, i) => b === originalHash[i])
          ? E.succeed([{ target: memberHash }] as never)
          : E.succeed([])
      );

      vi.mocked(mockOrganizationService.getOrganizationCoordinatorsLinks).mockReturnValue(
        E.succeed([])
      );
      vi.mocked(mockOrganizationService.getOrganizationContactsLinks).mockReturnValue(
        E.succeed([])
      );

      // Call with the UPDATE hash (simulating a URL with the update hash)
      const result = await E.runPromise(store.getLatestOrganization(updateHash as never));

      expect(result).not.toBeNull();
      // original_action_hash must be the CREATION hash, not the update hash
      expect(result!.original_action_hash).toBe(originalHash);
      // members must be populated (fetched with correct creation hash)
      expect(result!.members).toHaveLength(1);
    });

    it('should use record hash for Create actions (no original_action_address)', async () => {
      const creationHash = testOrganizations.main.original_action_hash!;
      const mockRecord = createMockRecord(testOrganizations.main, creationHash);
      // Create action has no type field (or type !== 'Update')

      vi.mocked(mockOrganizationService.getLatestOrganizationRecord).mockReturnValue(
        E.succeed(mockRecord)
      );
      vi.mocked(mockOrganizationService.getOrganizationMembersLinks).mockReturnValue(E.succeed([]));
      vi.mocked(mockOrganizationService.getOrganizationCoordinatorsLinks).mockReturnValue(
        E.succeed([])
      );
      vi.mocked(mockOrganizationService.getOrganizationContactsLinks).mockReturnValue(
        E.succeed([])
      );

      const result = await E.runPromise(store.getLatestOrganization(creationHash));

      expect(result).not.toBeNull();
      // For Create actions, original_action_hash is the record hash itself
      expect(result!.original_action_hash).toBe(creationHash);
    });
  });

  describe('getLatestOrganization keeps acceptedOrganizations to accepted ones (#411 review)', () => {
    const hash = testOrganizations.main.original_action_hash!;
    const readAs = (status_type: string) => {
      vi.mocked(mockOrganizationService.getLatestOrganizationRecord).mockReturnValue(
        E.succeed(createMockRecord(testOrganizations.main, hash))
      );
      vi.mocked(mockOrganizationService.getOrganizationMembersLinks).mockReturnValue(E.succeed([]));
      vi.mocked(mockOrganizationService.getOrganizationCoordinatorsLinks).mockReturnValue(
        E.succeed([])
      );
      vi.mocked(mockOrganizationService.getOrganizationContactsLinks).mockReturnValue(
        E.succeed([])
      );
      vi.mocked(mockAdministrationService.getLatestStatusRecordForEntity).mockReturnValue(
        E.succeed(statusRecord(status_type))
      );
      return E.runPromise(store.getLatestOrganization(hash));
    };
    const listed = () =>
      store.acceptedOrganizations.some(
        (o) => o.original_action_hash?.toString() === hash.toString()
      );

    it('does not add an organization that is not accepted', async () => {
      // The Admin menu reads every organization once a minute; the directory lists this.
      await readAs('pending');
      expect(listed()).toBe(false);
    });

    it('adds an accepted organization', async () => {
      await readAs('accepted');
      expect(listed()).toBe(true);
    });

    it('takes out an organization that has stopped being accepted', async () => {
      await readAs('accepted');
      await readAs('suspended indefinitely');
      expect(listed()).toBe(false);
    });

    afterAll(() => {
      vi.mocked(mockAdministrationService.getLatestStatusRecordForEntity).mockReturnValue(
        E.succeed(statusRecord('accepted'))
      );
    });
  });

  describe('createOrganization', () => {
    it('should create organization with required full_legal_name field', async () => {
      const newOrg: OrganizationInDHT = {
        name: 'New Test Organization',
        description: 'A new test organization',
        full_legal_name: 'New Test Organization LLC', // Required field
        email: 'new@test.com',
        urls: ['https://new-test.com'],
        location: 'Test City'
      };

      const mockRecord: HcRecord = {
        signed_action: {
          hashed: { hash: new Uint8Array([1, 2, 3, 4]) }
        },
        entry: {
          Present: {
            entry: newOrg
          }
        }
      } as unknown as HcRecord;

      vi.mocked(mockOrganizationService.createOrganization).mockReturnValue(E.succeed(mockRecord));

      const result = await E.runPromise(store.createOrganization(newOrg));

      expect(mockOrganizationService.createOrganization).toHaveBeenCalledWith(newOrg);
      expect(result).toBe(mockRecord);
    });
  });

  describe('updateOrganization', () => {
    it('should update organization with all fields including full_legal_name', async () => {
      const updatedOrg: OrganizationInDHT = {
        name: 'Updated Organization',
        description: 'Updated description',
        full_legal_name: 'Updated Organization Corp', // Updated legal name
        email: 'updated@test.com',
        urls: ['https://updated.com'],
        location: 'Updated City'
      };

      const actionHash = testOrganizations.main.original_action_hash;

      // Mock the initial record fetch (for getOrganizationByActionHash -> getLatestOrganization)
      const existingRecord = createMockRecord(testOrganizations.main, actionHash);

      vi.mocked(mockOrganizationService.getLatestOrganizationRecord).mockReturnValue(
        E.succeed(existingRecord)
      );

      vi.mocked(mockOrganizationService.getOrganizationMembersLinks).mockReturnValue(E.succeed([]));
      vi.mocked(mockOrganizationService.getOrganizationCoordinatorsLinks).mockReturnValue(
        E.succeed([])
      );
      vi.mocked(mockOrganizationService.getOrganizationContactsLinks).mockReturnValue(
        E.succeed([])
      );

      vi.mocked(mockOrganizationService.updateOrganization).mockReturnValue(E.succeed(true));

      const result = await E.runPromise(store.updateOrganization(actionHash!, updatedOrg));

      // The store calls updateOrganization with { original_action_hash, previous_action_hash, updated_organization }
      expect(mockOrganizationService.updateOrganization).toHaveBeenCalled();

      // updateOrganization returns UIOrganization | null, and after the update it refreshes
      // from getLatestOrganization which returns the enhanced organization
      expect(result).not.toBeUndefined();
    });
  });
});
