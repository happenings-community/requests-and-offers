import type { ActionHash, AgentPubKey, Record as HolochainRecord } from '@holochain/client';
import { decode } from '@msgpack/msgpack';
import {
  AdministrationServiceTag,
  AdministrationServiceLive
} from '$lib/services/zomes/administration.service';
import {
  CacheServiceTag,
  CacheServiceLive,
  type EntityCacheService
} from '$lib/utils/cache.svelte';
import {
  HolochainClientServiceLive,
  HolochainClientServiceTag
} from '$lib/services/HolochainClientService.svelte';
import { AdministrationError } from '$lib/errors/administration.errors';
import { CacheNotFoundError } from '$lib/errors';
import { storeEventBus } from '$lib/stores/storeEvents';
import { Effect as E, pipe } from 'effect';

// Import standardized store helpers
import {
  withLoadingState,
  createErrorHandler,
  createEntityFetcher,
  createStatusAwareEventEmitters,
  type LoadingStateSetter
} from '$lib/utils/store-helpers';
import type { UIUser, UIOrganization, UIStatus, Revision } from '$lib/types/ui';
import type { StatusInDHT, StatusType } from '$lib/types/holochain';
import { AdministrationEntity } from '$lib/types/holochain';
import usersStore from '$lib/stores/users.store.svelte';
import organizationsStore from '$lib/stores/organizations.store.svelte';
import { createWriteGuard } from '$lib/utils/store-helpers/write-guard';
import { decodedSuspensionEnd, remainingMs } from '$lib/utils/suspension';
import { formatDateTime } from '$lib/utils/dates';

// ============================================================================
// CONSTANTS
// ============================================================================

const CACHE_EXPIRY_MS = 5 * 60 * 1000; // 5 minutes

const ERROR_CONTEXTS = {
  GET_ALL_USERS: 'Failed to get all users',
  GET_ALL_ORGANIZATIONS: 'Failed to get all organizations',
  REGISTER_ADMINISTRATOR: 'Failed to register administrator',
  ADD_ADMINISTRATOR: 'Failed to add administrator',
  REMOVE_ADMINISTRATOR: 'Failed to remove administrator',
  CHECK_ADMINISTRATOR: 'Failed to check administrator status',
  GET_ADMINISTRATORS: 'Failed to get administrators',
  CREATE_STATUS: 'Failed to create status',
  GET_STATUS: 'Failed to get status',
  UPDATE_STATUS: 'Failed to update status',
  CLOSE_ORGANIZATION: 'Failed to close the organisation',
  GET_STATUS_REVISIONS: 'Failed to get status revisions',
  APPROVE_USER: 'Failed to approve user',
  REJECT_USER: 'Failed to reject user',
  APPROVE_ORGANIZATION: 'Failed to approve organization',
  REJECT_ORGANIZATION: 'Failed to reject organization',
  SUSPEND_USER: 'Failed to suspend user',
  SUSPEND_ORGANIZATION: 'Failed to suspend organization',
  UNSUSPEND_ENTITY: 'Failed to unsuspend entity',
  FETCH_USERS: 'Failed to fetch users',
  FETCH_ORGANIZATIONS: 'Failed to fetch organizations',
  REFRESH: 'Failed to refresh data',
  INITIALIZE: 'Failed to initialize administration store',
  CACHE_OPERATION: 'Cache operation failed',
  GET_ALL_REVISIONS_FOR_STATUS: 'Failed to get all revisions for status'
} as const;

// ============================================================================
// TYPE DEFINITIONS
// ============================================================================

type HolochainEntry = {
  Present: {
    entry: Uint8Array;
  };
};

export type AdministrationStore = {
  readonly allUsers: UIUser[];
  readonly allOrganizations: UIOrganization[];
  readonly administrators: UIUser[];
  readonly nonAdministrators: UIUser[];
  readonly allUsersStatusesHistory: Revision[];
  readonly allOrganizationsStatusesHistory: Revision[];
  readonly agentIsAdministrator: boolean;
  readonly isProgenitor: boolean;
  readonly loading: boolean;
  readonly error: string | null;
  readonly cache: EntityCacheService<UIUser | UIOrganization | UIStatus>;

  initialize: () => E.Effect<void, AdministrationError>;
  forceRefresh: () => E.Effect<void, AdministrationError>;
  fetchAllUsers: () => E.Effect<UIUser[], AdministrationError>;
  fetchAllOrganizations: () => E.Effect<UIOrganization[], AdministrationError>;
  fetchAllUsersStatusHistory: () => E.Effect<void, AdministrationError>;
  fetchAllOrganizationsStatusHistory: () => E.Effect<void, AdministrationError>;
  registerNetworkAdministrator: (
    entity_original_action_hash: ActionHash,
    agent_pubkeys: AgentPubKey[]
  ) => E.Effect<boolean, AdministrationError>;
  /** Invites an accepted user to be an administrator; they become one when they accept. */
  addNetworkAdministrator: (
    entity_original_action_hash: ActionHash
  ) => E.Effect<boolean, AdministrationError>;
  removeNetworkAdministrator: (
    entity_original_action_hash: ActionHash,
    agent_pubkeys: AgentPubKey[]
  ) => E.Effect<boolean, AdministrationError>;
  checkIfAgentIsAdministrator: () => E.Effect<boolean, AdministrationError>;
  getAllNetworkAdministrators: () => E.Effect<UIUser[], AdministrationError>;
  createStatus: (status: StatusInDHT) => E.Effect<HolochainRecord, AdministrationError>;
  getLatestStatusForEntity: (
    entity_original_action_hash: ActionHash,
    entity_type: AdministrationEntity
  ) => E.Effect<UIStatus | null, AdministrationError>;
  updateUserStatus: (
    entity_original_action_hash: ActionHash,
    status_original_action_hash: ActionHash,
    status_previous_action_hash: ActionHash,
    new_status: StatusInDHT
  ) => E.Effect<HolochainRecord, AdministrationError>;
  updateOrganizationStatus: (
    entity_original_action_hash: ActionHash,
    status_original_action_hash: ActionHash,
    status_previous_action_hash: ActionHash,
    new_status: StatusInDHT
  ) => E.Effect<HolochainRecord, AdministrationError>;
  /** A coordinator closes their organisation; an administrator or steward reopens it. */
  closeOrganization: (organization: ActionHash) => E.Effect<HolochainRecord, AdministrationError>;
  approveUser: (user: UIUser) => E.Effect<HolochainRecord, AdministrationError>;
  rejectUser: (user: UIUser) => E.Effect<HolochainRecord, AdministrationError>;
  suspendUser: (
    user: UIUser,
    reason?: string,
    suspended_until?: number
  ) => E.Effect<HolochainRecord, AdministrationError>;
  unsuspendUser: (user: UIUser) => E.Effect<HolochainRecord, AdministrationError>;
  approveOrganization: (
    organization: UIOrganization
  ) => E.Effect<HolochainRecord, AdministrationError>;
  rejectOrganization: (
    organization: UIOrganization
  ) => E.Effect<HolochainRecord, AdministrationError>;
  suspendOrganization: (
    organization: UIOrganization,
    reason?: string,
    suspended_until?: number
  ) => E.Effect<HolochainRecord, AdministrationError>;
  unsuspendOrganization: (
    organization: UIOrganization
  ) => E.Effect<HolochainRecord, AdministrationError>;
  refreshAll: () => E.Effect<void, AdministrationError>;
  /**
   * Re-reads the user and organization lists in the background: no loading
   * flag, and the answer is dropped if a status was written while it was on
   * its way, so a poll never shows the state from before that write (#340's
   * rule, applied to these lists).
   */
  refreshLists: () => E.Effect<void, AdministrationError>;
  invalidateCache: () => void;
  getAllRevisionsForStatus: (
    entity: UIUser | UIOrganization
  ) => E.Effect<UIStatus[], AdministrationError>;
  getEntityStatusHistory: (
    entity: UIUser | UIOrganization
  ) => E.Effect<Revision[], AdministrationError>;
  hasAnyAdministrators: () => E.Effect<boolean, AdministrationError>;
};

// ============================================================================
// ERROR HANDLING
// ============================================================================

/**
 * Standardized error handler for Administration operations
 */
const handleAdministrationError = createErrorHandler(
  AdministrationError.fromError,
  'Administration operation failed'
);

// ============================================================================
// EVENT EMISSION HELPERS
// ============================================================================

/**
 * Create standardized event emitters for Administration entities
 */
const userEventEmitters = createStatusAwareEventEmitters<UIUser>('user');
const organizationEventEmitters = createStatusAwareEventEmitters<UIOrganization>('organization');

// ============================================================================
// DATA FETCHING HELPERS
// ============================================================================

/**
 * Create standardized entity fetchers for Administration entities
 */
const userEntityFetcher = createEntityFetcher<UIUser, AdministrationError>(
  handleAdministrationError
);

const organizationEntityFetcher = createEntityFetcher<UIOrganization, AdministrationError>(
  handleAdministrationError
);

// ============================================================================
// UTILITY FUNCTIONS
// ============================================================================

/**
 * Gets the type of entity
 * @param entity - The entity to get the type of
 * @returns The type of entity
 */
const getEntityType = (entity: UIUser | UIOrganization): AdministrationEntity => {
  if ('user_type' in entity) {
    return AdministrationEntity.Users;
  }
  return AdministrationEntity.Organizations;
};

/**
 * Creates a UIStatus from a Record
 * @param record - The record to create the UIStatus from
 * @returns The created UIStatus or null if parsing fails
 */
const createUIStatusFromRecord = (record: HolochainRecord): UIStatus | null => {
  try {
    console.log('🔍 createUIStatusFromRecord - raw record:', record);
    console.log('🔍 createUIStatusFromRecord - record.entry:', record.entry);

    if (!record.entry || typeof record.entry !== 'object') {
      console.error('❌ Invalid record entry:', record.entry);
      return null;
    }

    // Handle both Present and ActionNotPresent cases
    let entryData: Uint8Array;
    const recordEntry = record.entry as HolochainEntry;

    if (recordEntry.Present && recordEntry.Present.entry) {
      entryData = recordEntry.Present.entry;
      console.log('📦 Found Present.entry - entryData:', entryData);
    } else {
      console.error('❌ No valid entry found in record. Structure:', recordEntry);
      return null;
    }

    console.log('🔍 entryData before decode (type:', typeof entryData, '):', entryData);

    // Decode MessagePack data
    let decodedData: unknown;
    try {
      decodedData = decode(entryData);
      console.log('✅ MessagePack decode successful. Type:', typeof decodedData);
      console.log('🔍 Decoded data structure:', decodedData);
      console.log(
        '🔍 Decoded data keys:',
        decodedData && typeof decodedData === 'object' ? Object.keys(decodedData) : 'Not an object'
      );
    } catch (decodeError) {
      console.error('❌ MessagePack decode failed:', decodeError);
      return null;
    }

    // Extract status data with multiple fallback strategies
    let status_type: string = 'unknown';
    let reason: string | undefined = undefined;
    let suspended_until: number | undefined = undefined;

    if (decodedData && typeof decodedData === 'object') {
      // Strategy 1: Direct property access
      const decodedObj = decodedData as any;
      if (decodedObj.status_type) {
        status_type = String(decodedObj.status_type);
        reason = decodedObj.reason ? String(decodedObj.reason) : undefined;
        suspended_until = decodedSuspensionEnd(decodedObj.suspended_until);
        console.log('✅ Strategy 1 (direct access) succeeded:', {
          status_type,
          reason,
          suspended_until
        });
      }
      // Strategy 2: Array structure (sometimes MessagePack returns arrays for structs)
      else if (Array.isArray(decodedData) && decodedData.length >= 1) {
        status_type = decodedData[0] ? String(decodedData[0]) : 'unknown';
        reason = decodedData[1] ? String(decodedData[1]) : undefined;
        suspended_until = decodedSuspensionEnd(decodedData[2]);
        console.log('✅ Strategy 2 (array access) succeeded:', {
          status_type,
          reason,
          suspended_until
        });
      }
      // Strategy 3: Nested object structure
      else if ((decodedData as any).status && typeof (decodedData as any).status === 'object') {
        const statusObj = (decodedData as any).status;
        status_type = statusObj.status_type ? String(statusObj.status_type) : 'unknown';
        reason = statusObj.reason ? String(statusObj.reason) : undefined;
        suspended_until = decodedSuspensionEnd(statusObj.suspended_until);
        console.log('✅ Strategy 3 (nested object) succeeded:', {
          status_type,
          reason,
          suspended_until
        });
      } else {
        console.warn('⚠️ No strategy succeeded. DecodedData structure:', decodedData);
        console.warn('⚠️ Available properties:', Object.keys(decodedData));
        return null;
      }
    } else {
      console.error('❌ Decoded data is not an object:', typeof decodedData, decodedData);
      return null;
    }

    // Validate and normalize status_type
    const normalizedStatusType = validateAndNormalizeStatusType(status_type);

    // If we can't normalize to a valid status type, return null
    if (normalizedStatusType === null) {
      console.warn(`⚠️ Cannot normalize status type "${status_type}" to a valid StatusType`);
      return null;
    }

    console.log('🎯 Final extracted values:', {
      original_status_type: status_type,
      normalized_status_type: normalizedStatusType,
      reason,
      suspended_until
    });

    const result: UIStatus = {
      status_type: normalizedStatusType,
      reason: reason || undefined,
      suspended_until: suspended_until ?? undefined,
      // What a temporary suspension had left when this revision was written: the status
      // history shows it. Both are microseconds; the result is milliseconds.
      duration: remainingMs(suspended_until, record.signed_action.hashed.content.header.timestamp),
      original_action_hash: record.signed_action.hashed.hash,
      previous_action_hash: record.signed_action.hashed.hash,
      // In milliseconds, as convertToUIStatus gives created_at from a read (the action's
      // time is in microseconds). A status remembered from a write stands in for a read
      // in the member and organisation lists for up to a minute (preferRecentWrites), so
      // created_at read from those lists means the same whichever it came from. (A read
      // gives no updated_at; a write's is in the same unit.)
      created_at: Math.floor(record.signed_action.hashed.content.header.timestamp / 1000),
      updated_at: Math.floor(record.signed_action.hashed.content.header.timestamp / 1000)
    };

    console.log('🎉 createUIStatusFromRecord - final result:', result);
    return result;
  } catch (error) {
    console.error('💥 Unexpected error in createUIStatusFromRecord:', error);
    return null;
  }
};

/**
 * Validates and normalizes a status type string
 * @param statusType - The status type to validate
 * @returns The normalized status type or null if invalid
 */
const validateAndNormalizeStatusType = (statusType: string): StatusType | null => {
  const validStatusTypes: StatusType[] = [
    'pending',
    'accepted',
    'rejected',
    'archived',
    'suspended temporarily',
    'suspended indefinitely'
  ];
  const normalized = statusType?.toLowerCase()?.trim();

  // Direct match
  if (validStatusTypes.includes(normalized as StatusType)) {
    return normalized as StatusType;
  }

  // Fuzzy matching for common variations
  const fuzzyMatches: Record<string, StatusType> = {
    accept: 'accepted',
    approve: 'accepted',
    approved: 'accepted',
    reject: 'rejected',
    denied: 'rejected',
    deny: 'rejected',
    suspend: 'suspended temporarily',
    suspended: 'suspended temporarily',
    'temp suspended': 'suspended temporarily',
    temporary: 'suspended temporarily',
    indefinite: 'suspended indefinitely',
    indefinitely: 'suspended indefinitely',
    banned: 'suspended indefinitely',
    permanent: 'suspended indefinitely',
    perm: 'suspended indefinitely',
    archive: 'archived',
    archived: 'archived'
  };

  if (fuzzyMatches[normalized]) {
    console.log(`🔄 Fuzzy matched "${statusType}" to "${fuzzyMatches[normalized]}"`);
    return fuzzyMatches[normalized];
  }

  console.warn(`⚠️ Unknown status type: "${statusType}". Cannot normalize to valid StatusType.`);
  return null;
};

/**
 * Converts StatusInDHT to UIStatus
 * @param status - The status to convert
 * @param timestamp - The current timestamp
 * @param original_action_hash - The original action hash of the status record
 * @param previous_action_hash - The previous action hash of the status record
 * @returns The converted UIStatus
 */
const convertToUIStatus = (
  status: StatusInDHT,
  timestamp?: number,
  original_action_hash?: ActionHash,
  previous_action_hash?: ActionHash
): UIStatus => ({
  status_type: status.status_type,
  reason: status.reason,
  suspended_until: status.suspended_until,
  duration: timestamp ? calculateDuration(status.suspended_until, timestamp) : undefined,
  // When this status revision was written, in milliseconds (the action timestamp is in
  // microseconds). The admin queue compares it with the profile's last edit (#331).
  created_at: timestamp ? Math.floor(timestamp / 1000) : undefined,
  original_action_hash: original_action_hash!,
  previous_action_hash: previous_action_hash ?? original_action_hash!
});

/**
 * How long a suspension had left when its status revision was written, in milliseconds.
 * Both are Holochain timestamps, in microseconds: the end and the revision's action. The
 * text end this replaced was read as milliseconds and the action's microseconds taken from
 * it, so the history always showed no time left.
 */
const calculateDuration = (
  suspendedUntil?: number | null,
  timestamp?: number
): number | undefined => remainingMs(suspendedUntil, timestamp);

// Note: withLoadingState is now imported from store-helpers

// ============================================================================
// DATA FETCHING HELPERS
// ============================================================================

// Note: createEntityFetcher is now replaced with administrationEntityFetcher from store-helpers

// ============================================================================
// CACHE OPERATIONS HELPERS
// ============================================================================

// Note: Cache sync helper will be replaced with createGenericCacheSyncHelper during store factory creation

// ============================================================================
// EVENT EMISSION HELPERS
// ============================================================================

/**
 * Creates standardized event emission helpers with backward compatibility
 */
const createEventEmitters = () => {
  const emitUserStatusUpdated = (user: UIUser, source: string = 'administration-store'): void => {
    try {
      storeEventBus.emit('user:status:updated', { user }, source);
      userEventEmitters.emitStatusChanged?.(user);
    } catch (error) {
      console.error('Failed to emit user:status:updated event:', error);
    }
  };

  const emitUserAccepted = (user: UIUser): void => {
    try {
      storeEventBus.emit('user:accepted', { user });
    } catch (error) {
      console.error('Failed to emit user:accepted event:', error);
    }
  };

  const emitOrganizationStatusUpdated = (
    organization: UIOrganization,
    source: string = 'administration-store'
  ): void => {
    try {
      storeEventBus.emit('organization:status:updated', { organization }, source);
      organizationEventEmitters.emitStatusChanged?.(organization);
    } catch (error) {
      console.error('Failed to emit organization:status:updated event:', error);
    }
  };

  const emitOrganizationAccepted = (organization: UIOrganization): void => {
    try {
      storeEventBus.emit('organization:accepted', { organization });
    } catch (error) {
      console.error('Failed to emit organization:accepted event:', error);
    }
  };

  const emitAdministratorAdded = (administrator: UIUser): void => {
    try {
      storeEventBus.emit('administrator:added', { administrator });
      userEventEmitters.emitCreated(administrator);
    } catch (error) {
      console.error('Failed to emit administrator:added event:', error);
    }
  };

  const emitAdministratorRemoved = (administratorHash: ActionHash): void => {
    try {
      storeEventBus.emit('administrator:removed', { administratorHash });
      userEventEmitters.emitDeleted(administratorHash);
    } catch (error) {
      console.error('Failed to emit administrator:removed event:', error);
    }
  };

  return {
    emitUserStatusUpdated,
    emitUserAccepted,
    emitOrganizationStatusUpdated,
    emitOrganizationAccepted,
    emitAdministratorAdded,
    emitAdministratorRemoved
  };
};

// ============================================================================
// STATUS MANAGEMENT HELPERS
// ============================================================================

/**
 * Creates helper for status management operations
 */

// ============================================================================
// ADMINISTRATOR MANAGEMENT HELPERS
// ============================================================================

const hashKey = (user: UIUser): string | undefined => user.original_action_hash?.toString();

/**
 * The members who are not administrators. Derived from both lists, so it is right whatever
 * order they load in: opened directly, /admin/administrators reads the administrators before
 * the members (dogfooding of 21 November, F1).
 */
const nonAdministratorsOf = (allUsers: UIUser[], administrators: UIUser[]): UIUser[] => {
  const adminHashes = new Set(administrators.map(hashKey));
  return allUsers.filter((user) => {
    const userHash = hashKey(user);
    return userHash !== undefined && !adminHashes.has(userHash);
  });
};

/**
 * Keeps the administrators list in step with a write that just succeeded, so the table does
 * not wait for a reload (F2). The member is taken from the loaded members, where the Add
 * Administrator dialog picked them.
 */
const createAdministratorManager = (administrators: UIUser[], allUsers: UIUser[]) => {
  const markAdministrator = (entityHash: ActionHash): void => {
    const key = entityHash.toString();
    if (administrators.some((admin) => hashKey(admin) === key)) return;
    const user = allUsers.find((u) => hashKey(u) === key);
    if (user) administrators.push(user);
  };

  const unmarkAdministrator = (entityHash: ActionHash): void => {
    const key = entityHash.toString();
    const index = administrators.findIndex((admin) => hashKey(admin) === key);
    if (index !== -1) administrators.splice(index, 1);
  };

  return { markAdministrator, unmarkAdministrator };
};

// ============================================================================
// STORE FACTORY FUNCTION
// ============================================================================

/**
 * ADMINISTRATION STORE - DEMONSTRATING STANDARDIZED STORE HELPER PATTERNS
 *
 * This store demonstrates the use of the 9 standardized helper functions adapted for administration:
 *
 * 1. createUIEntityFromRecord - Entity creation from Holochain records (UIStatus creation)
 * 2. createGenericCacheSyncHelper - Cache-to-state synchronization for users/organizations
 * 3. createStatusAwareEventEmitters - Type-safe event emission with status support
 * 4. withLoadingState - Consistent loading/error state management
 * 5. createStatusTransitionHelper - Status workflow management (pending/accepted/rejected/suspended)
 * 6. createEntityCreationHelper - Standardized entity creation with validation
 * 7. processMultipleRecordCollections - Handling complex API responses with multiple collections
 * 8. createErrorHandler - Domain-specific error handling
 * 9. createEntityFetcher - Data fetching with loading state and error handling
 *
 * This administration store manages users, organizations, and their status transitions,
 * serving as a comprehensive example of status-aware entity management.
 *
 * @returns An Effect that creates an administration store with state and methods
 */
export const createAdministrationStore = (): E.Effect<
  AdministrationStore,
  never,
  AdministrationServiceTag | CacheServiceTag | HolochainClientServiceTag
> =>
  E.gen(function* () {
    const administrationService = yield* AdministrationServiceTag;
    const cacheService = yield* CacheServiceTag;
    const holochainClientService = yield* HolochainClientServiceTag;

    // ========================================================================
    // STATE INITIALIZATION
    // ========================================================================
    const allUsers: UIUser[] = $state([]);
    const allOrganizations: UIOrganization[] = $state([]);
    const administrators: UIUser[] = $state([]);
    const nonAdministrators: UIUser[] = $derived(nonAdministratorsOf(allUsers, administrators));
    const allUsersStatusesHistory: Revision[] = $state([]);
    const allOrganizationsStatusesHistory: Revision[] = $state([]);
    let agentIsAdministrator: boolean = $state(false);
    let isProgenitor: boolean = $state(false);
    let loading: boolean = $state(false);
    let error: string | null = $state(null);

    // Reset state function to clear all data
    const resetState = () => {
      allUsers.length = 0;
      allOrganizations.length = 0;
      administrators.length = 0;
      allUsersStatusesHistory.length = 0;
      allOrganizationsStatusesHistory.length = 0;
      agentIsAdministrator = false;
      isProgenitor = false;
      loading = false;
      error = null;
    };

    // ========================================================================
    // HELPER INITIALIZATION WITH STANDARDIZED UTILITIES
    // ========================================================================

    // 1. LOADING STATE MANAGEMENT - Using LoadingStateSetter interface
    const setters: LoadingStateSetter = {
      setLoading: (value) => {
        loading = value;
      },
      setError: (value) => {
        error = value;
      }
    };

    const {
      emitUserStatusUpdated,
      emitUserAccepted,
      emitOrganizationStatusUpdated,
      emitOrganizationAccepted
    } = createEventEmitters();

    const { markAdministrator, unmarkAdministrator } = createAdministratorManager(
      administrators,
      allUsers
    );

    // Create cache using the cache service
    const cache = yield* cacheService.createEntityCache<UIUser | UIOrganization | UIStatus>(
      {
        expiryMs: CACHE_EXPIRY_MS,
        debug: false
      },
      (key: string) => E.fail(new CacheNotFoundError({ key })) // Simple fallback for mixed cache
    );

    const invalidateCache = (): void => {
      E.runSync(cache.clear());
      allUsers.length = 0;
      allOrganizations.length = 0;
      administrators.length = 0;
      allUsersStatusesHistory.length = 0;
      allOrganizationsStatusesHistory.length = 0;
      agentIsAdministrator = false;
      isProgenitor = false;
      setters.setError(null);
    };

    // ========================================================================
    // STORE METHODS
    // ========================================================================

    const initializeIsProgenitor = (): E.Effect<void, AdministrationError> =>
      pipe(
        administrationService.isProgenitor(),
        E.tap((result) => {
          isProgenitor = result;
          return E.void;
        }),
        E.asVoid,
        E.catchAll(() => E.void)
      );

    const initialize = (): E.Effect<void, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          E.all([
            fetchAllUsers(),
            fetchAllOrganizations(),
            checkIfAgentIsAdministrator(),
            initializeIsProgenitor()
          ]),
          E.flatMap(() =>
            E.all([fetchAllUsersStatusHistory(), fetchAllOrganizationsStatusHistory()])
          ),
          E.asVoid,
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.INITIALIZE))
          )
        )
      )(setters);

    const forceRefresh = (): E.Effect<void, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          // Clear cache and state first
          E.sync(() => {
            cache.clear();
            resetState();
          }),
          E.flatMap(() =>
            E.all([fetchAllUsers(), fetchAllOrganizations(), checkIfAgentIsAdministrator()])
          ),
          E.flatMap(() =>
            E.all([fetchAllUsersStatusHistory(), fetchAllOrganizationsStatusHistory()])
          ),
          E.asVoid,
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.INITIALIZE))
          )
        )
      )(setters);

    /** Every user with their latest status, read from the DHT. */
    // **A status this administrator wrote stands until a read returns one at least as new**
    // (#411, walk of 16 November). A status is read through a link that each write
    // replaces, from the network, so for about a minute after a write a read can still
    // answer with the status before it; applied, it put an accepted or suspended member
    // back where they were until the network caught up. Keyed by the entity's original
    // action hash, with the write's time in milliseconds, as reads give it.
    const recentWrites = new Map<string, { status: UIStatus; at: number }>();

    const rememberWrite = (entity: ActionHash, record: HolochainRecord): void => {
      const status = createUIStatusFromRecord(record);
      if (!status) return;
      const at = Math.floor(record.signed_action.hashed.content.header.timestamp / 1000);
      recentWrites.set(entity.toString(), { status, at });
    };

    const preferRecentWrites = <T extends { original_action_hash?: ActionHash; status?: UIStatus }>(
      entries: T[]
    ): T[] =>
      entries.map((entry) => {
        const key = entry.original_action_hash?.toString();
        const written = key ? recentWrites.get(key) : undefined;
        if (!key || !written) return entry;
        // The network has caught up with the write, or someone has written since.
        if ((entry.status?.created_at ?? 0) >= written.at) {
          recentWrites.delete(key);
          return entry;
        }
        return { ...entry, status: written.status };
      });

    const readAllUsers = (): E.Effect<UIUser[], AdministrationError> =>
      pipe(
        administrationService.getAllUsersLinks(),
        E.flatMap((links) =>
          E.all(
            links.map((link) =>
              pipe(
                // getLatestUser reads the member's status itself; a second read here
                // added one call per member and organisation to every refresh.
                usersStore.getLatestUser(link.target),
                E.catchAll(() => E.succeed(null))
              )
            )
          )
        ),
        E.map((users) => preferRecentWrites(users.filter((u): u is UIUser => u !== null))),
        E.catchAll((error) =>
          E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.FETCH_USERS))
        )
      );

    const fetchAllUsers = (): E.Effect<UIUser[], AdministrationError> =>
      userEntityFetcher(readAllUsers, {
        targetArray: allUsers,
        errorContext: ERROR_CONTEXTS.FETCH_USERS,
        setters
      });

    /** Every organization with its latest status, read from the DHT. */
    const readAllOrganizations = (): E.Effect<UIOrganization[], AdministrationError> =>
      pipe(
        administrationService.getAllOrganizationsLinks(),
        E.flatMap((links) =>
          E.all(
            links.map((link) =>
              pipe(
                // getLatestOrganization reads the organization's status itself; a second
                // read here doubled the calls of every refresh (#411 review).
                organizationsStore.getLatestOrganization(link.target),
                E.catchAll(() => E.succeed(null))
              )
            )
          )
        ),
        E.map((organizations) =>
          preferRecentWrites(organizations.filter((o): o is UIOrganization => o !== null))
        ),
        E.catchAll((error) =>
          E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.FETCH_ORGANIZATIONS))
        )
      );

    const fetchAllOrganizations = (): E.Effect<UIOrganization[], AdministrationError> =>
      organizationEntityFetcher(readAllOrganizations, {
        targetArray: allOrganizations,
        errorContext: ERROR_CONTEXTS.FETCH_ORGANIZATIONS,
        setters
      });

    // A background re-read that started before this member's status write is
    // thrown away: it would replace the lists with the state from before it.
    const listsGuard = createWriteGuard();

    const refreshLists = (): E.Effect<void, AdministrationError> => {
      const keep = listsGuard.begin();
      return pipe(
        E.all([readAllUsers(), readAllOrganizations()]),
        E.map(([users, organizations]) => {
          if (!keep()) return;
          allUsers.splice(0, allUsers.length, ...users);
          allOrganizations.splice(0, allOrganizations.length, ...organizations);
        })
      );
    };

    const registerNetworkAdministrator = (
      entity_original_action_hash: ActionHash,
      agent_pubkeys: AgentPubKey[]
    ): E.Effect<boolean, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          administrationService.registerNetworkAdministrator(
            entity_original_action_hash,
            agent_pubkeys
          ),
          E.tap((success) => {
            if (success) {
              markAdministrator(entity_original_action_hash);
            }
          }),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.REGISTER_ADMINISTRATOR))
          )
        )
      )(setters);

    const addNetworkAdministrator = (
      entity_original_action_hash: ActionHash
    ): E.Effect<boolean, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          // First, verify the target user has "accepted" status
          getLatestStatusForEntity(entity_original_action_hash, AdministrationEntity.Users),
          E.flatMap((status) => {
            if (!status || status.status_type !== 'accepted') {
              return E.fail(
                AdministrationError.fromError(
                  new Error('User must have "accepted" status to become an administrator'),
                  'Status validation failed'
                )
              );
            }
            return E.succeed(status);
          }),
          // Then invite them: they become an administrator when they accept (ruling 46),
          // so nothing is marked here.
          E.flatMap(() =>
            administrationService.invite({
              invitee: entity_original_action_hash,
              offer: { Role: { role: 'admin', scope: null } }
            })
          ),
          E.map(() => true),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.ADD_ADMINISTRATOR))
          )
        )
      )(setters);

    const removeNetworkAdministrator = (
      entity_original_action_hash: ActionHash,
      agent_pubkeys: AgentPubKey[]
    ): E.Effect<boolean, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          administrationService.removeAdministrator({
            entity: AdministrationEntity.Network,
            entity_original_action_hash,
            agent_pubkeys
          }),
          E.tap((success) => {
            if (success) {
              unmarkAdministrator(entity_original_action_hash);
            }
          }),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.REMOVE_ADMINISTRATOR))
          )
        )
      )(setters);

    const checkIfAgentIsAdministrator = (): E.Effect<boolean, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          E.tryPromise({
            try: async () => {
              const appInfo = await holochainClientService.getAppInfo();
              return appInfo?.agent_pub_key;
            },
            catch: () => new Error('Failed to get agent public key')
          }),
          E.flatMap((agentPubKey) =>
            agentPubKey
              ? administrationService.checkIfAgentIsAdministrator({
                  entity: AdministrationEntity.Network,
                  agent_pubkey: agentPubKey
                })
              : E.fail(new Error('No agent public key found'))
          ),
          E.tap((isAdmin) => {
            agentIsAdministrator = isAdmin;
          }),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.CHECK_ADMINISTRATOR))
          )
        )
      )(setters);

    const getAllNetworkAdministrators = (): E.Effect<UIUser[], AdministrationError> =>
      withLoadingState(() =>
        pipe(
          administrationService.getAllAdministratorsLinks(AdministrationEntity.Network),
          E.flatMap((links) =>
            E.all(
              links.map((link) => {
                const entityHash = link.target as ActionHash;
                return pipe(
                  usersStore.getUserAgents(entityHash),
                  E.flatMap((agents) => {
                    const firstAgent = agents[0];
                    if (!firstAgent) {
                      return E.succeed(null as UIUser | null);
                    }
                    return usersStore.getUserByAgentPubKey(firstAgent);
                  }),
                  E.catchAll(() => E.succeed(null)),
                  E.map(
                    (user) =>
                      user ||
                      ({
                        // Fallback minimal placeholder
                        original_action_hash: entityHash,
                        user_type: 'advocate',
                        name: `Admin ${entityHash.toString().substring(0, 6)}...`,
                        nickname: `Admin ${entityHash.toString().substring(0, 6)}...`,
                        // No invented address: members are shown admins' real
                        // contact details only (#331).
                        email: ''
                      } as UIUser)
                  )
                );
              })
            )
          ),
          E.map((users) => users.filter((u): u is UIUser => u !== null)),
          E.tap((admins) => {
            administrators.splice(0, administrators.length, ...admins);
          }),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.GET_ADMINISTRATORS))
          )
        )
      )(setters);

    /**
     * Check if any network administrators exist
     * Used to determine if first-admin registration is allowed
     */
    const hasAnyAdministrators = (): E.Effect<boolean, AdministrationError> =>
      pipe(
        administrationService.getAllAdministratorsLinks(AdministrationEntity.Network),
        E.map((links) => links.length > 0),
        E.catchAll((error) =>
          E.fail(AdministrationError.fromError(error, 'Failed to check administrator count'))
        )
      );

    const createStatus = (status: StatusInDHT): E.Effect<HolochainRecord, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          administrationService.createStatus(status),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.CREATE_STATUS))
          )
        )
      )(setters);

    const getLatestStatusForEntity = (
      entity_original_action_hash: ActionHash,
      entity_type: AdministrationEntity
    ): E.Effect<UIStatus | null, AdministrationError> =>
      pipe(
        administrationService.getLatestStatusRecordForEntity({
          entity: entity_type,
          entity_original_action_hash
        }),
        E.map((record) => {
          if (!record) return null;
          const raw = decode((record.entry as HolochainEntry).Present.entry) as StatusInDHT;
          // The end through the same reader as every other path: an integer, or none.
          const decodedStatus: StatusInDHT = {
            ...raw,
            suspended_until: decodedSuspensionEnd(raw.suspended_until)
          };
          const action = record.signed_action.hashed.content;
          // For status updates: previous_action_hash should be the current status action hash
          // This is the action hash of the status entry that would be updated
          const currentStatusActionHash = record.signed_action.hashed.hash;

          return convertToUIStatus(
            decodedStatus,
            action.header.timestamp,
            currentStatusActionHash, // This is the "original" action hash for this status
            currentStatusActionHash // This is also the "previous" action hash for updates
          );
        }),
        E.catchAll((error) =>
          E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.GET_STATUS))
        )
      );

    const updateUserStatus = (
      entity_original_action_hash: ActionHash,
      status_original_action_hash: ActionHash,
      status_previous_action_hash: ActionHash,
      new_status: StatusInDHT
    ): E.Effect<HolochainRecord, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          administrationService.updateEntityStatus({
            entity: AdministrationEntity.Users,
            entity_original_action_hash,
            status_original_action_hash,
            status_previous_action_hash,
            new_status: {
              status_type: new_status.status_type,
              reason: new_status.reason,
              suspended_until: new_status.suspended_until,
              created_at: Date.now(),
              updated_at: Date.now()
            }
          }),
          E.tap(async (record) => {
            rememberWrite(entity_original_action_hash, record);
            // Find the user entity to emit the updated event
            const userIndex = allUsers.findIndex(
              (u) => u.original_action_hash?.toString() === entity_original_action_hash.toString()
            );
            if (userIndex !== -1) {
              // Update the user's status locally for immediate reactivity
              const updatedStatus = createUIStatusFromRecord(record);
              if (updatedStatus) {
                // Create a new user object and replace the entire array to trigger Svelte reactivity
                const updatedUser = { ...allUsers[userIndex], status: updatedStatus };
                const newAllUsers = [...allUsers];
                newAllUsers[userIndex] = updatedUser;

                console.log('🔄 AdministrationStore - Updating allUsers array:', {
                  userIndex,
                  userName: updatedUser.name,
                  oldStatus: allUsers[userIndex].status?.status_type,
                  newStatus: updatedStatus.status_type,
                  totalUsers: newAllUsers.length
                });

                listsGuard.wrote();
                allUsers.splice(0, allUsers.length, ...newAllUsers);
                emitUserStatusUpdated(updatedUser, 'updateUserStatus');
              }
            }
          }),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.UPDATE_STATUS))
          )
        )
      )(setters);

    const closeOrganization = (
      organization: ActionHash
    ): E.Effect<HolochainRecord, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          administrationService.closeOrganization(organization),
          E.tap((record) => rememberWrite(organization, record)),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.CLOSE_ORGANIZATION))
          )
        )
      )(setters);

    const updateOrganizationStatus = (
      entity_original_action_hash: ActionHash,
      status_original_action_hash: ActionHash,
      status_previous_action_hash: ActionHash,
      new_status: StatusInDHT
    ): E.Effect<HolochainRecord, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          administrationService.updateEntityStatus({
            entity: AdministrationEntity.Organizations,
            entity_original_action_hash,
            status_original_action_hash,
            status_previous_action_hash,
            new_status: {
              status_type: new_status.status_type,
              reason: new_status.reason,
              suspended_until: new_status.suspended_until,
              created_at: Date.now(),
              updated_at: Date.now()
            }
          }),
          E.tap(async (record) => {
            rememberWrite(entity_original_action_hash, record);
            // Find the organization entity to emit the updated event
            const orgIndex = allOrganizations.findIndex(
              (o) => o.original_action_hash?.toString() === entity_original_action_hash.toString()
            );
            if (orgIndex !== -1) {
              // Update the organization's status locally for immediate reactivity
              const updatedStatus = createUIStatusFromRecord(record);
              if (updatedStatus) {
                // Create a new organization object and replace the entire array to trigger Svelte reactivity
                const updatedOrganization = {
                  ...allOrganizations[orgIndex],
                  status: updatedStatus
                };
                const newAllOrganizations = [...allOrganizations];
                newAllOrganizations[orgIndex] = updatedOrganization;
                listsGuard.wrote();
                allOrganizations.splice(0, allOrganizations.length, ...newAllOrganizations);
                emitOrganizationStatusUpdated(updatedOrganization, 'updateOrganizationStatus');
              }
            }
          }),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.UPDATE_STATUS))
          )
        )
      )(setters);

    const approveUser = (user: UIUser): E.Effect<HolochainRecord, AdministrationError> =>
      pipe(
        E.succeed(user),
        E.flatMap((u) => {
          if (!u.status?.original_action_hash) {
            return E.fail(new Error('User status information missing'));
          }
          const previousActionHash = u.status.previous_action_hash || u.status.original_action_hash;

          return updateUserStatus(
            u.original_action_hash!,
            u.status.original_action_hash,
            previousActionHash,
            { status_type: 'accepted' }
          );
        }),
        E.tap(() => {
          // Construct updated user with accepted status to avoid emitting stale data
          const updatedUser: UIUser = {
            ...user,
            status: user.status ? { ...user.status, status_type: 'accepted' as const } : undefined
          };
          emitUserStatusUpdated(updatedUser);
          emitUserAccepted(updatedUser);
        }),
        E.catchAll((error) =>
          E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.APPROVE_USER))
        )
      );

    const rejectUser = (user: UIUser): E.Effect<HolochainRecord, AdministrationError> =>
      pipe(
        E.succeed(user),
        E.flatMap((u) => {
          if (!u.status?.original_action_hash) {
            return E.fail(new Error('User status information missing'));
          }
          // For the first status update, previous_action_hash can be the same as original_action_hash
          const previousActionHash = u.status.previous_action_hash || u.status.original_action_hash;
          return updateUserStatus(
            u.original_action_hash!,
            u.status.original_action_hash,
            previousActionHash,
            { status_type: 'rejected' }
          );
        }),
        E.tap(() => {
          emitUserStatusUpdated(user);
          // Don't fetch ALL users status history after each operation - it's too expensive
          // The status update is already handled locally
        }),
        E.catchAll((error) =>
          E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.REJECT_USER))
        )
      );

    const approveOrganization = (
      organization: UIOrganization
    ): E.Effect<HolochainRecord, AdministrationError> =>
      pipe(
        E.succeed(organization),
        E.flatMap((org) => {
          if (!org.status?.original_action_hash) {
            return E.fail(new Error('Organization status information missing'));
          }
          // For the first status update, previous_action_hash can be the same as original_action_hash
          const previousActionHash =
            org.status.previous_action_hash || org.status.original_action_hash;
          return updateOrganizationStatus(
            org.original_action_hash!,
            org.status.original_action_hash,
            previousActionHash,
            { status_type: 'accepted' }
          );
        }),
        E.tap(() => {
          // Construct updated organization with accepted status to avoid emitting stale data
          const updatedOrganization: UIOrganization = {
            ...organization,
            status: organization.status
              ? { ...organization.status, status_type: 'accepted' as const }
              : undefined
          };
          emitOrganizationStatusUpdated(updatedOrganization);
          emitOrganizationAccepted(updatedOrganization);
        }),
        E.catchAll((error) =>
          E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.APPROVE_ORGANIZATION))
        )
      );

    const rejectOrganization = (
      organization: UIOrganization
    ): E.Effect<HolochainRecord, AdministrationError> =>
      pipe(
        E.succeed(organization),
        E.flatMap((org) => {
          if (!org.status?.original_action_hash) {
            return E.fail(new Error('Organization status information missing'));
          }
          // For the first status update, previous_action_hash can be the same as original_action_hash
          const previousActionHash =
            org.status.previous_action_hash || org.status.original_action_hash;
          return updateOrganizationStatus(
            org.original_action_hash!,
            org.status.original_action_hash,
            previousActionHash,
            { status_type: 'rejected' }
          );
        }),
        E.tap(() => {
          emitOrganizationStatusUpdated(organization);
          // Don't invalidate entire cache - just clear org-specific cache entries
          // invalidateCache() resets agentIsAdministrator which causes redirect
          // Refresh status history after status change
          // Removed expensive fetchAllOrganizationsStatusHistory() call that blocked UI;
        }),
        E.catchAll((error) =>
          E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.REJECT_ORGANIZATION))
        )
      );

    const fetchAllUsersStatusHistory = (): E.Effect<void, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          // Fetch users rather than trusting in-memory state — on direct
          // navigation to the status-history page, allUsers is still empty.
          fetchAllUsers(),
          E.tap((users) =>
            E.sync(() =>
              console.log(
                `📋 TDD: Starting to fetch status history for ${users.length} users:`,
                users.map((u) => ({
                  name: u.name,
                  hash: u.original_action_hash?.toString().slice(0, 8)
                }))
              )
            )
          ),
          E.flatMap((users) => {
            const usersWithHashes = users.filter((user) => user.original_action_hash);
            console.log(`📋 TDD: Users with action hashes: ${usersWithHashes.length}`);

            return E.all(
              usersWithHashes.map((user, index) =>
                pipe(
                  getEntityStatusHistory(user),
                  E.tap((revisions) => {
                    console.log(
                      `📋 TDD: User ${index + 1}/${usersWithHashes.length} - ${user.name}: Got ${revisions.length} revisions`
                    );
                    revisions.forEach((rev, revIndex) => {
                      console.log(
                        `  📝 Revision ${revIndex + 1}: ${rev.status?.status_type} at ${new Date(rev.timestamp || 0).toISOString()}`
                      );
                    });
                  }),
                  E.catchAll((error) => {
                    console.error(
                      `❌ TDD: Failed to get status history for user ${user.name}:`,
                      error
                    );
                    return E.succeed([] as Revision[]);
                  })
                )
              )
            );
          }),
          E.map((allRevisions) => {
            const flatRevisions = allRevisions.flat();
            console.log(
              `📋 TDD: Total revisions collected across all users: ${flatRevisions.length}`
            );
            console.log(
              `📋 TDD: Revisions breakdown:`,
              flatRevisions.map((rev) => ({
                user: rev.entity?.name,
                status: rev.status?.status_type,
                timestamp: new Date(rev.timestamp || 0).toISOString()
              }))
            );
            return flatRevisions;
          }),
          E.tap((revisions) => {
            console.log(
              `📋 TDD: Setting allUsersStatusesHistory with ${revisions.length} revisions`
            );
            allUsersStatusesHistory.splice(0, allUsersStatusesHistory.length, ...revisions);
            console.log(
              `📋 TDD: allUsersStatusesHistory now contains ${allUsersStatusesHistory.length} items`
            );
          }),
          E.asVoid,
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, 'Failed to fetch users status history'))
          )
        )
      )(setters);

    const fetchAllOrganizationsStatusHistory = (): E.Effect<void, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          // Fetch organizations rather than trusting in-memory state — on direct
          // navigation to the status-history page, allOrganizations is still empty.
          fetchAllOrganizations(),
          E.flatMap((organizations) =>
            E.all(
              organizations
                .filter((organization) => organization.original_action_hash) // Only fetch for organizations with proper hashes
                .map((organization) =>
                  pipe(
                    getEntityStatusHistory(organization),
                    E.catchAll(() => E.succeed([] as Revision[]))
                  )
                )
            )
          ),
          E.map((allRevisions) => allRevisions.flat()),
          E.tap((revisions) => {
            allOrganizationsStatusesHistory.splice(
              0,
              allOrganizationsStatusesHistory.length,
              ...revisions
            );
          }),
          E.asVoid,
          E.catchAll((error) =>
            E.fail(
              AdministrationError.fromError(error, 'Failed to fetch organizations status history')
            )
          )
        )
      )(setters);

    const suspendUser = (
      user: UIUser,
      reason?: string,
      suspended_until?: number
    ): E.Effect<HolochainRecord, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          E.succeed(user),
          E.flatMap((u) => {
            if (!u.status?.original_action_hash) {
              return E.fail(new Error('User status information missing'));
            }
            const previousActionHash =
              u.status.previous_action_hash || u.status.original_action_hash;
            const statusType = suspended_until ? 'suspended temporarily' : 'suspended indefinitely';
            return updateUserStatus(
              u.original_action_hash!,
              u.status.original_action_hash,
              previousActionHash,
              {
                status_type: statusType,
                reason: reason || 'Suspended by administrator',
                suspended_until
              }
            );
          }),
          E.tap(() => {
            emitUserStatusUpdated(user);
            // Don't fetch ALL users status history after each operation - it's too expensive
            // The status update is already handled locally
          }),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.SUSPEND_USER))
          )
        )
      )(setters);

    const unsuspendUser = (user: UIUser): E.Effect<HolochainRecord, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          E.succeed(user),
          E.flatMap((u) => {
            if (!u.status?.original_action_hash) {
              return E.fail(new Error('User status information missing'));
            }
            const previousActionHash =
              u.status.previous_action_hash || u.status.original_action_hash;
            return updateUserStatus(
              u.original_action_hash!,
              u.status.original_action_hash,
              previousActionHash,
              { status_type: 'accepted' }
            );
          }),
          E.tap(() => {
            emitUserStatusUpdated(user);
            // Don't fetch ALL users status history after each operation - it's too expensive
            // The status update is already handled locally
          }),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.UNSUSPEND_ENTITY))
          )
        )
      )(setters);

    const suspendOrganization = (
      organization: UIOrganization,
      reason?: string,
      suspended_until?: number
    ): E.Effect<HolochainRecord, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          E.succeed(organization),
          E.flatMap((org) => {
            if (!org.status?.original_action_hash) {
              return E.fail(new Error('Organization status information missing'));
            }
            const previousActionHash =
              org.status.previous_action_hash || org.status.original_action_hash;
            const statusType = suspended_until ? 'suspended temporarily' : 'suspended indefinitely';
            return updateOrganizationStatus(
              org.original_action_hash!,
              org.status.original_action_hash,
              previousActionHash,
              {
                status_type: statusType,
                reason: reason || 'Suspended by administrator',
                suspended_until
              }
            );
          }),
          E.tap(() => {
            emitOrganizationStatusUpdated(organization);
            // Don't invalidate entire cache - invalidateCache() resets agentIsAdministrator
            // Refresh status history after status change
            // Removed expensive fetchAllOrganizationsStatusHistory() call that blocked UI;
          }),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.SUSPEND_ORGANIZATION))
          )
        )
      )(setters);

    const unsuspendOrganization = (
      organization: UIOrganization
    ): E.Effect<HolochainRecord, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          E.succeed(organization),
          E.flatMap((org) => {
            if (!org.status?.original_action_hash) {
              return E.fail(new Error('Organization status information missing'));
            }
            const previousActionHash =
              org.status.previous_action_hash || org.status.original_action_hash;
            return updateOrganizationStatus(
              org.original_action_hash!,
              org.status.original_action_hash,
              previousActionHash,
              { status_type: 'accepted' }
            );
          }),
          E.tap(() => {
            emitOrganizationStatusUpdated(organization);
            // Don't invalidate entire cache - invalidateCache() resets agentIsAdministrator
            // Refresh status history after status change
            // Removed expensive fetchAllOrganizationsStatusHistory() call that blocked UI;
          }),
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.UNSUSPEND_ENTITY))
          )
        )
      )(setters);

    const refreshAll = (): E.Effect<void, AdministrationError> =>
      withLoadingState(() =>
        pipe(
          E.all([
            fetchAllUsers(),
            fetchAllOrganizations(),
            getAllNetworkAdministrators(),
            fetchAllUsersStatusHistory(),
            fetchAllOrganizationsStatusHistory()
          ]),
          E.asVoid,
          E.catchAll((error) =>
            E.fail(AdministrationError.fromError(error, ERROR_CONTEXTS.REFRESH))
          )
        )
      )(setters);

    const getAllRevisionsForStatus = (
      entity: UIUser | UIOrganization
    ): E.Effect<UIStatus[], AdministrationError> =>
      pipe(
        E.succeed(entity),
        E.filterOrFail(
          (entity): entity is typeof entity & { original_action_hash: ActionHash } =>
            !!entity.original_action_hash,
          () =>
            AdministrationError.fromError(
              new Error('Entity has no original_action_hash'),
              ERROR_CONTEXTS.GET_ALL_REVISIONS_FOR_STATUS
            )
        ),
        E.flatMap((entity) =>
          getLatestStatusForEntity(entity.original_action_hash, getEntityType(entity))
        ),
        E.filterOrFail(
          (status): status is UIStatus & { original_action_hash: ActionHash } =>
            !!status?.original_action_hash,
          () =>
            AdministrationError.fromError(
              new Error('Status record not found'),
              ERROR_CONTEXTS.GET_ALL_REVISIONS_FOR_STATUS
            )
        ),
        E.flatMap((status) =>
          administrationService.getAllRevisionsForStatus(status.original_action_hash)
        ),
        E.map((records) =>
          records
            .map(createUIStatusFromRecord)
            .filter((status): status is UIStatus => status !== null)
        ),
        E.mapError((e) =>
          AdministrationError.fromError(e, ERROR_CONTEXTS.GET_ALL_REVISIONS_FOR_STATUS)
        )
      );

    const getEntityStatusHistory = (
      entity: UIUser | UIOrganization
    ): E.Effect<Revision[], AdministrationError> =>
      pipe(
        E.gen(function* () {
          return yield* pipe(
            E.succeed(entity),
            E.tap((entity) => {
              console.log(
                `🔍 Getting status history for entity: ${entity.name} (${entity.original_action_hash?.toString().slice(0, 8)})`
              );
            }),
            E.filterOrFail(
              (entity): entity is typeof entity & { original_action_hash: ActionHash } =>
                !!entity.original_action_hash,
              () =>
                AdministrationError.fromError(
                  new Error('Entity has no original_action_hash'),
                  ERROR_CONTEXTS.GET_ALL_REVISIONS_FOR_STATUS
                )
            ),
            E.flatMap((entity) => {
              const entityType = getEntityType(entity);

              return pipe(
                // Get the latest status record for this entity
                administrationService.getLatestStatusRecordForEntity({
                  entity: entityType,
                  entity_original_action_hash: entity.original_action_hash
                }),
                E.tap((latestStatusRecord) => {
                  console.log(
                    `🔍 Latest status record for ${entity.name}:`,
                    latestStatusRecord ? 'Found' : 'Not found'
                  );
                }),
                E.filterOrFail(
                  (record): record is HolochainRecord => !!record,
                  () =>
                    AdministrationError.fromError(
                      new Error('No status record found for entity'),
                      ERROR_CONTEXTS.GET_ALL_REVISIONS_FOR_STATUS
                    )
                ),
                E.flatMap((latestStatusRecord) => {
                  // The backend resolves any hash in the update chain back to the
                  // original Create, so the latest record's own hash is enough.
                  const originalStatusHash = latestStatusRecord.signed_action.hashed.hash;
                  console.log(
                    `🔍 Original status hash for ${entity.name}: ${originalStatusHash.toString().slice(0, 8)}`
                  );

                  return pipe(
                    administrationService.getAllRevisionsForStatus(originalStatusHash),
                    E.tap((backendRecords) => {
                      console.log(
                        `🔍 Backend returned ${backendRecords.length} revision records for ${entity.name}`
                      );
                    }),
                    E.map((allRecords) => {
                      // Sort records chronologically
                      const sortedRecords = (allRecords as HolochainRecord[]).sort(
                        (a: HolochainRecord, b: HolochainRecord) =>
                          a.signed_action.hashed.content.header.timestamp -
                          b.signed_action.hashed.content.header.timestamp
                      );

                      console.log(
                        `🔍 Processing ${sortedRecords.length} total records for ${entity.name}`
                      );

                      // Convert records to revisions
                      const revisions = sortedRecords
                        .map((record: HolochainRecord, index) => {
                          const uiStatus = createUIStatusFromRecord(record);
                          const timestamp = record.signed_action.hashed.content.header.timestamp;

                          if (!uiStatus) {
                            console.warn(
                              `⚠️ Failed to parse status for ${entity.name}, record ${index + 1}`
                            );
                            return null;
                          }

                          console.log(
                            `✅ Parsed revision ${index + 1} for ${entity.name}: ${uiStatus.status_type} at ${new Date(timestamp).toISOString()}`
                          );

                          return {
                            status: uiStatus,
                            timestamp,
                            entity
                          } as Revision;
                        })
                        .filter((revision): revision is Revision => revision !== null);

                      console.log(
                        `🎯 Final result for ${entity.name}: ${revisions.length} revisions`
                      );
                      revisions.forEach((rev, index) => {
                        console.log(
                          `   ${index + 1}. ${rev.status?.status_type} - ${rev.status?.reason || 'No reason'} (${formatDateTime(rev.timestamp || 0)})`
                        );
                      });

                      return revisions;
                    })
                  );
                })
              );
            }),
            E.mapError((e) =>
              AdministrationError.fromError(e, ERROR_CONTEXTS.GET_ALL_REVISIONS_FOR_STATUS)
            )
          );
        })
      );

    // ========================================================================
    // STORE INTERFACE RETURN
    // ========================================================================

    return {
      get allUsers() {
        return allUsers;
      },
      get allOrganizations() {
        return allOrganizations;
      },
      get administrators() {
        return administrators;
      },
      get nonAdministrators() {
        return nonAdministrators;
      },
      get allUsersStatusesHistory() {
        return allUsersStatusesHistory;
      },
      get allOrganizationsStatusesHistory() {
        return allOrganizationsStatusesHistory;
      },
      get agentIsAdministrator() {
        return agentIsAdministrator;
      },
      get isProgenitor() {
        return isProgenitor;
      },
      get loading() {
        return loading;
      },
      get error() {
        return error;
      },
      get cache() {
        return cache;
      },

      initialize,
      forceRefresh,
      fetchAllUsers,
      fetchAllOrganizations,
      fetchAllUsersStatusHistory,
      fetchAllOrganizationsStatusHistory,
      registerNetworkAdministrator,
      addNetworkAdministrator,
      removeNetworkAdministrator,
      checkIfAgentIsAdministrator,
      getAllNetworkAdministrators,
      createStatus,
      getLatestStatusForEntity,
      updateUserStatus,
      updateOrganizationStatus,
      closeOrganization,
      approveUser,
      rejectUser,
      suspendUser,
      unsuspendUser,
      approveOrganization,
      rejectOrganization,
      suspendOrganization,
      unsuspendOrganization,
      refreshAll,
      refreshLists,
      invalidateCache,
      getAllRevisionsForStatus,
      getEntityStatusHistory,
      hasAnyAdministrators
    };
  });

// ============================================================================
// STORE INSTANCE CREATION
// ============================================================================

const administrationStore: AdministrationStore = pipe(
  createAdministrationStore(),
  E.provide(AdministrationServiceLive),
  E.provide(CacheServiceLive),
  E.provide(HolochainClientServiceLive),
  E.runSync
);

export default administrationStore;
