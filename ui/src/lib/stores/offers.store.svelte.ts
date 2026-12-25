import type { ActionHash, Record } from '@holochain/client';
import { isListingOfType, listingTypeOf } from '$lib/utils/listing-record';
import { listingChain } from '$lib/services/mappers/proposal-links';
import type { ListingType } from '$lib/types/holochain';
import {
  OffersServiceTag,
  OffersServiceLive,
  type OffersService
} from '$lib/services/zomes/offers.service';
import type { UIOffer } from '$lib/types/ui';
import type { OfferInDHT, OfferInput } from '$lib/types/holochain';
import { actionHashToSchemaType } from '$lib/utils/type-bridges';
import { listingAuthorship } from '$lib/utils/listing-authorship';
import usersStore from '$lib/stores/users.store.svelte';
import serviceTypesStore from '$lib/stores/serviceTypes.store.svelte';

import {
  CacheServiceTag,
  CacheServiceLive,
  type EntityCacheService
} from '$lib/utils/cache.svelte';
import { Effect as E, pipe } from 'effect';
import { OfferError } from '../errors/offers.errors';
import { OFFER_CONTEXTS } from '../errors/error-contexts';
import { CacheNotFoundError } from '$lib/errors';
import { CACHE_EXPIRY } from '$lib/utils/constants';

// Import standardized store helpers
import {
  withLoadingState,
  createErrorHandler,
  createGenericCacheSyncHelper,
  createEntityFetcher,
  createStandardEventEmitters,
  createUIEntityFromRecord,
  type LoadingStateSetter
} from '$lib/utils/store-helpers';
import { HolochainClientServiceLive } from '../services/HolochainClientService.svelte';

// ============================================================================
// CONSTANTS
// ============================================================================

const CACHE_EXPIRY_MS = CACHE_EXPIRY.OFFERS;

// ============================================================================
// TYPE DEFINITIONS
// ============================================================================

// Define a proper Entry type to avoid using 'any'
type HolochainEntry = {
  Present: {
    entry: Uint8Array;
  };
};

export type OffersStore = {
  readonly offers: UIOffer[];
  readonly activeOffers: UIOffer[];
  readonly archivedOffers: UIOffer[];
  readonly loading: boolean;
  readonly error: string | null;
  readonly cache: EntityCacheService<UIOffer>;

  getOffer: (offerHash: ActionHash) => E.Effect<UIOffer | null, OfferError>;
  /** Which kind of listing a hash names, read once from the record itself. */
  getListingType: (hash: ActionHash) => E.Effect<ListingType | null, OfferError>;
  getLatestOffer: (originalActionHash: ActionHash) => E.Effect<UIOffer | null, OfferError>;
  getActiveOffers: () => E.Effect<UIOffer[], OfferError>;
  getArchivedOffers: () => E.Effect<UIOffer[], OfferError>;
  getUserOffers: (userHash: ActionHash) => E.Effect<UIOffer[], OfferError>;
  getUserActiveOffers: (userHash: ActionHash) => E.Effect<UIOffer[], OfferError>;
  getUserArchivedOffers: (userHash: ActionHash) => E.Effect<UIOffer[], OfferError>;
  /** A member's own removed offers, read fresh each time, for My Listings. */
  getUserRemovedOffers: (userHash: ActionHash) => E.Effect<UIOffer[], OfferError>;
  getOrganizationOffers: (organizationHash: ActionHash) => E.Effect<UIOffer[], OfferError>;
  createOffer: (offer: OfferInput, organizationHash?: ActionHash) => E.Effect<Record, OfferError>;
  updateOffer: (
    originalActionHash: ActionHash,
    previousActionHash: ActionHash,
    updatedOffer: OfferInput
  ) => E.Effect<Record, OfferError>;
  /** Removes an offer (ruling 51); `reason` is required from anyone but its creator. */
  removeOffer: (offerHash: ActionHash, reason?: string | null) => E.Effect<void, OfferError>;
  /** Restores a removed offer to active. */
  restoreOffer: (offerHash: ActionHash, reason?: string | null) => E.Effect<void, OfferError>;
  archiveOffer: (offerHash: ActionHash) => E.Effect<void, OfferError>;
  getMyListings: (userHash: ActionHash) => E.Effect<UIOffer[], OfferError>;
  getOffersByTag: (tag: string) => E.Effect<UIOffer[], OfferError>;
  hasActiveOffers: () => E.Effect<boolean, OfferError>;
  invalidateCache: () => void;
};

// ============================================================================
// ERROR HANDLING
// ============================================================================

/**
 * Standardized error handler for Offer operations
 */
const handleOfferError = createErrorHandler(OfferError.fromError, 'Offer operation failed');

// ============================================================================
// EVENT EMISSION HELPERS
// ============================================================================

/**
 * Create standardized event emitters for Offer entities
 */
const offerEventEmitters = createStandardEventEmitters<UIOffer>('offer');

// ============================================================================
// DATA FETCHING HELPERS
// ============================================================================

/**
 * Create standardized entity fetcher for Offers
 */
const offerEntityFetcher = createEntityFetcher<UIOffer, OfferError>(handleOfferError);

// ============================================================================
// ENTITY CREATION HELPERS
// ============================================================================

/**
 * Creates a complete UIOffer from a record using standardized helper pattern
 * This demonstrates the use of createUIEntityFromRecord from store-helpers
 */
const createUIOffer = createUIEntityFromRecord<OfferInDHT, UIOffer>(
  (entry, actionHash, timestamp, additionalData) => {
    const serviceTypeHashes = (additionalData?.serviceTypeHashes as ActionHash[]) || [];
    const mediumOfExchangeHashes = (additionalData?.mediumOfExchangeHashes as ActionHash[]) || [];
    const creator = additionalData?.creator as ActionHash; // Only ActionHash, no fallback
    const authorPubKey = additionalData?.authorPubKey as Uint8Array | undefined;
    const organization = additionalData?.organization as ActionHash;

    return {
      ...entry,
      original_action_hash: actionHash,
      previous_action_hash: actionHash,
      creator,
      organization,
      // Holochain action timestamps are microseconds; UI dates are milliseconds.
      created_at: Math.floor(timestamp / 1000),
      updated_at: Math.floor(timestamp / 1000),
      service_type_hash: serviceTypeHashes[0],
      medium_of_exchange_hashes: mediumOfExchangeHashes,
      // Absent unless the enhanced path set it, which is what marks a listing whose
      // links nobody has read yet.
      terms_load: additionalData?.termsLoad as 'ok' | 'failed' | undefined,
      // Temporary field for permission checking fallback
      authorPubKey,
      lastChangedBy: additionalData?.lastChangedBy as Uint8Array | undefined
    };
  }
);

/**
 * Creates enhanced UIOffer from record with additional processing
 * This handles service types and medium of exchange relationships
 */
const createEnhancedUIOffer = (
  record: Record,
  offersService: OffersService
): E.Effect<UIOffer, OfferError> => {
  const offerHash = record.signed_action.hashed.hash;

  return pipe(
    E.all({
      // Who posted it and who last changed it: never the last editor as creator (#692).
      authorship: listingAuthorship(record, offersService.getOfferCreator),
      serviceTypeHashes: pipe(
        serviceTypesStore.getServiceTypesForEntity({
          original_action_hash: actionHashToSchemaType(offerHash),
          entity: 'offer'
        }),
        // A read that worked, said so. A failed one is marked rather than flattened
        // to [], which is indistinguishable from a listing that names none: that is
        // what made the detail pages say "No service types specified" for both.
        E.map((hashes) => ({ hashes, ok: true })),
        E.orElse(() => E.succeed({ hashes: [] as ActionHash[], ok: false }))
      ),
      mediumOfExchangeHashes: pipe(
        offersService.getMediumsOfExchangeForOffer(offerHash),
        // A read that worked, said so. A failed one is marked rather than flattened
        // to [], which is indistinguishable from a listing that names none: that is
        // what made the detail pages say "No service types specified" for both.
        E.map((hashes) => ({ hashes, ok: true })),
        E.orElse(() => E.succeed({ hashes: [] as ActionHash[], ok: false }))
      ),
      // A failed read shows as no organization, matching the fallbacks above.
      // Deliberate on this read path: the listing still renders without it.
      organization: pipe(
        offersService.getOfferOrganization(offerHash),
        E.orElse(() => E.succeed(null))
      )
    }),
    E.flatMap(({ authorship, serviceTypeHashes, mediumOfExchangeHashes, organization }) => {
      const additionalData = {
        termsLoad: serviceTypeHashes.ok && mediumOfExchangeHashes.ok ? 'ok' : 'failed',
        serviceTypeHashes: serviceTypeHashes.hashes,
        mediumOfExchangeHashes: mediumOfExchangeHashes.hashes,
        creator: authorship.creator,
        authorPubKey: authorship.authorPubKey, // only for an original record (#692)
        lastChangedBy: authorship.lastChangedBy,
        organization: organization ?? undefined
      };

      const entity = createUIOffer(record, additionalData);
      return entity
        ? E.succeed(entity)
        : E.fail(
            OfferError.fromError(
              new Error('Failed to create UI entity'),
              OFFER_CONTEXTS.DECODE_OFFERS
            )
          );
    }),
    E.mapError((error) => OfferError.fromError(error, OFFER_CONTEXTS.DECODE_OFFERS))
  );
};

/**
 * Converts UI OfferInput to compatible format for service calls
 * This resolves the type bridge issue between UI types (Uint8Array) and service types (string)
 */
const convertOfferInputForService = (input: OfferInput): OfferInput => ({
  ...input,
  service_type_hash:
    typeof input.service_type_hash === 'string'
      ? input.service_type_hash
      : actionHashToSchemaType(input.service_type_hash),
  medium_of_exchange_hashes: input.medium_of_exchange_hashes.map((hash) =>
    typeof hash === 'string' ? hash : actionHashToSchemaType(hash)
  )
});

/**
 * Cache lookup function for offers
 */
const offerCacheLookup = (key: string): E.Effect<UIOffer, CacheNotFoundError, never> => {
  return E.fail(new CacheNotFoundError({ key }));
};

// ============================================================================
// STORE FACTORY FUNCTION
// ============================================================================

/**
 * OFFERS STORE - USING STANDARDIZED STORE HELPER PATTERNS
 *
 * This store demonstrates the integration of standardized helper functions following the Service Types template:
 *
 * 1. createUIEntityFromRecord - Entity creation from Holochain records
 * 2. createGenericCacheSyncHelper - Cache-to-state synchronization
 * 3. createStandardEventEmitters - Type-safe event emission
 * 4. withLoadingState - Consistent loading/error state management
 * 5. createEntityCreationHelper - Standardized entity creation with validation
 * 6. createErrorHandler - Domain-specific error handling
 * 7. createEntityFetcher - Data fetching with loading state and error handling
 *
 * This implementation focuses on consistent patterns for CRUD operations with
 * proper error handling, caching, and event emission.
 *
 * @returns An Effect that creates an offers store with state and methods
 */
export const createOffersStore = (): E.Effect<
  OffersStore,
  never,
  OffersServiceTag | CacheServiceTag
> =>
  E.gen(function* () {
    const offersService = yield* OffersServiceTag;
    const cacheService = yield* CacheServiceTag;

    // ========================================================================
    // STATE INITIALIZATION
    // ========================================================================
    const offers: UIOffer[] = $state([]);
    const activeOffers: UIOffer[] = $state([]);
    const archivedOffers: UIOffer[] = $state([]);
    let loading: boolean = $state(false);
    let error: string | null = $state(null);

    // ===== HELPER FUNCTIONS =====

    // 1. LOADING STATE MANAGEMENT - Using LoadingStateSetter interface
    const setters: LoadingStateSetter = {
      setLoading: (value) => {
        loading = value;
      },
      setError: (value) => {
        error = value;
      }
    };

    // 2. CACHE SYNCHRONIZATION - Using createGenericCacheSyncHelper
    // Keyed by the status values themselves: the helper files a listing back under
    // entityArrays[listing.status], and ListingStatus is 'Active' / 'Archived'.
    const { syncCacheToState } = createGenericCacheSyncHelper({
      all: offers,
      Active: activeOffers,
      Archived: archivedOffers
    });

    // 3. EVENT EMITTERS - Using createStandardEventEmitters
    const eventEmitters = offerEventEmitters;

    // 4. CACHE MANAGEMENT - Using standardized cache lookup pattern
    const cache = yield* cacheService.createEntityCache<UIOffer>(
      {
        expiryMs: CACHE_EXPIRY_MS,
        debug: false
      },
      offerCacheLookup
    );

    // 5. ENTITY CREATION - Using createEntityCreationHelper

    // ===== STATE MANAGEMENT FUNCTIONS =====

    const invalidateCache = (): void => {
      E.runSync(cache.clear());
      offers.length = 0;
      activeOffers.length = 0;
      archivedOffers.length = 0;
      setters.setError(null);
    };

    // ===== CORE CRUD OPERATIONS =====

    const createOffer = (
      offer: OfferInput,
      organizationHash?: ActionHash
    ): E.Effect<Record, OfferError> =>
      withLoadingState(() =>
        pipe(
          E.succeed(convertOfferInputForService(offer)),
          E.flatMap((serviceOffer) => offersService.createOffer(serviceOffer, organizationHash)),
          E.tap((record) => {
            const authorPubKey = record.signed_action.hashed.content.header.author;
            const creator = usersStore.currentUser?.original_action_hash;
            const entity = createUIOffer(record, {
              authorPubKey,
              creator,
              serviceTypeHashes: [offer.service_type_hash],
              mediumOfExchangeHashes: offer.medium_of_exchange_hashes
            });
            if (entity) {
              E.runSync(cache.set(record.signed_action.hashed.hash.toString(), entity));
              syncCacheToState(entity, 'add');
              eventEmitters.emitCreated(entity);
            }
          }),
          E.catchAll((error) => E.fail(OfferError.fromError(error, OFFER_CONTEXTS.CREATE_OFFER)))
        )
      )(setters);

    const getActiveOffers = (): E.Effect<UIOffer[], OfferError> =>
      offerEntityFetcher(
        () =>
          pipe(
            offersService.getActiveOffersRecords(),
            E.flatMap((records) =>
              E.all(
                records
                  .filter(
                    (record) =>
                      record &&
                      record.signed_action &&
                      record.signed_action.hashed &&
                      record.entry &&
                      (record.entry as HolochainEntry).Present &&
                      (record.entry as HolochainEntry).Present.entry
                  )
                  .map((record) => createEnhancedUIOffer(record, offersService))
              )
            ),
            E.tap((uiOffers) =>
              E.sync(() => {
                // Clear and replace active offers
                activeOffers.length = 0;
                uiOffers.forEach((uiOffer) => {
                  const offerHash = uiOffer.original_action_hash;
                  if (offerHash) {
                    E.runSync(cache.set(offerHash.toString(), uiOffer));
                    activeOffers.push(uiOffer);
                  }
                });
              })
            ),
            E.catchAll((error) => {
              const errorMessage = String(error);
              if (errorMessage.includes('Client not connected')) {
                console.warn('Holochain client not connected, returning empty offers array');
                return E.succeed([]);
              }
              return E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_ALL_OFFERS));
            })
          ),
        {
          targetArray: activeOffers,
          errorContext: OFFER_CONTEXTS.GET_ALL_OFFERS,
          setters
        }
      );

    const getArchivedOffers = (): E.Effect<UIOffer[], OfferError> =>
      offerEntityFetcher(
        () =>
          pipe(
            offersService.getArchivedOffersRecords(),
            E.flatMap((records) =>
              E.all(
                records
                  .filter(
                    (record) =>
                      record &&
                      record.signed_action &&
                      record.signed_action.hashed &&
                      record.entry &&
                      (record.entry as HolochainEntry).Present &&
                      (record.entry as HolochainEntry).Present.entry
                  )
                  .map((record) => createEnhancedUIOffer(record, offersService))
              )
            ),
            E.tap((uiOffers) =>
              E.sync(() => {
                // Clear and replace archived offers
                archivedOffers.length = 0;
                uiOffers.forEach((uiOffer) => {
                  const offerHash = uiOffer.original_action_hash;
                  if (offerHash) {
                    E.runSync(cache.set(offerHash.toString(), uiOffer));
                    archivedOffers.push(uiOffer);
                  }
                });
              })
            ),
            E.catchAll((error) => {
              const errorMessage = String(error);
              if (errorMessage.includes('Client not connected')) {
                console.warn(
                  'Holochain client not connected, returning empty archived offers array'
                );
                return E.succeed([]);
              }
              return E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_ALL_OFFERS));
            })
          ),
        {
          targetArray: archivedOffers,
          errorContext: OFFER_CONTEXTS.GET_ALL_OFFERS,
          setters
        }
      );

    /**
     * What kind of listing a hash names.
     *
     * **The underlying read is type-agnostic**: `get_latest_offer_record` is a bare `get`,
     * so it returns whatever record the hash names, offer or request. That is the bug
     * everywhere else and the useful property here, because a caller holding only a hash
     * can learn the type once and then ask the right store, rather than trying both and
     * taking whichever answered.
     */
    const getListingType = (hash: ActionHash): E.Effect<ListingType | null, OfferError> =>
      pipe(
        offersService.getLatestOfferRecord(hash),
        E.map((record) => (record ? listingTypeOf(record) : null))
      );

    const getOffer = (offerHash: ActionHash): E.Effect<UIOffer | null, OfferError> =>
      withLoadingState(() =>
        pipe(
          cache.get(offerHash.toString()),
          E.catchTag('CacheNotFoundError', () => {
            // Cache miss is expected on page refresh, continue to fetch from service
            return E.succeed(null);
          }),
          E.flatMap((cachedOffer) => {
            if (cachedOffer) {
              return E.succeed(cachedOffer);
            }

            return pipe(
              offersService.getLatestOfferRecord(offerHash),
              E.flatMap((record) => {
                if (!record) return E.succeed(null);
                // A read by hash does not check the entry type, so a listing of the
                // other kind arrives here looking like a offer. Refused, and
                // deliberately not cached: a wrong entity in the cache would be
                // returned to every later reader.
                if (!isListingOfType(record, 'Offer')) return E.succeed(null);

                // Use enhanced creation to fetch related data (service types, medium of exchange)
                return pipe(
                  createEnhancedUIOffer(record, offersService),
                  E.map((offer) => {
                    if (offer) {
                      // The record is the latest revision, whose own hash is not the
                      // listing's. Keep the hash it was asked for, as getLatestOffer does;
                      // previous_action_hash stays the revision's.
                      offer.original_action_hash = offerHash;
                      E.runSync(cache.set(offerHash.toString(), offer));
                      syncCacheToState(offer, 'add');
                    }
                    return offer;
                  })
                );
              }),
              E.catchAll((error) => {
                const errorMessage = String(error);
                if (errorMessage.includes('Client not connected')) {
                  console.warn('Holochain client not connected, returning null');
                  return E.succeed(null);
                }
                // Preserve original error context for debugging
                console.error('Failed to fetch offer from service:', error);
                return E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_OFFER));
              })
            );
          }),
          E.catchAll((error) => {
            // Log the error for debugging while still providing a user-friendly message
            console.error('Unexpected error in getOffer:', error);
            return E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_OFFER));
          })
        )
      )(setters);

    const updateOffer = (
      originalActionHash: ActionHash,
      previousActionHash: ActionHash,
      updatedOffer: OfferInput
    ): E.Effect<Record, OfferError> =>
      withLoadingState(() =>
        pipe(
          offersService.updateOffer(originalActionHash, previousActionHash, updatedOffer),
          E.flatMap((record) =>
            pipe(
              createEnhancedUIOffer(record, offersService),
              E.map((updatedUIOffer) => {
                // CRITICAL: Preserve the original creation hash to match list entities
                // The list contains entities with original_action_hash pointing to the creation hash
                // (from get_all_offers which returns original records, not updates)
                updatedUIOffer.original_action_hash = originalActionHash;
                updatedUIOffer.updated_at = Date.now();

                // Cache with the original creation hash (same key used by list entities)
                E.runSync(cache.set(originalActionHash.toString(), updatedUIOffer));
                syncCacheToState(updatedUIOffer, 'update');
                eventEmitters.emitUpdated(updatedUIOffer);

                return { record, updatedOffer: updatedUIOffer };
              })
            )
          ),
          E.map(({ record }) => record),
          E.catchAll((error) => E.fail(OfferError.fromError(error, OFFER_CONTEXTS.UPDATE_OFFER)))
        )
      )(setters);

    const removeOffer = (
      offerHash: ActionHash,
      reason?: string | null
    ): E.Effect<void, OfferError> =>
      withLoadingState(() =>
        pipe(
          // The chain is read first: the hREA store needs it to find the proposals an
          // edit noted under another hash, and a removed listing's proposal goes with it.
          E.promise(() =>
            listingChain(
              offerHash,
              (h) => E.runPromise(offersService.getLatestOfferRecord(h)),
              (h) => E.runPromise(offersService.getOfferRecord(h))
            )
          ),
          E.tap(() => offersService.removeOffer(offerHash, reason)),
          E.tap(() => {
            E.runSync(cache.invalidate(offerHash.toString()));
            const existing = offers.find(
              (o) =>
                o.original_action_hash && o.original_action_hash.toString() === offerHash.toString()
            );
            if (existing) {
              syncCacheToState(existing, 'remove');
            }
          }),
          E.tap((chainHashes) =>
            E.sync(() => eventEmitters.emitDeleted(offerHash, { chainHashes }))
          ),
          E.asVoid,
          E.catchAll((error) => E.fail(OfferError.fromError(error, OFFER_CONTEXTS.DELETE_OFFER)))
        )
      )(setters);

    const restoreOffer = (
      offerHash: ActionHash,
      reason?: string | null
    ): E.Effect<void, OfferError> =>
      withLoadingState(() =>
        pipe(
          offersService.restoreOffer(offerHash, reason),
          E.flatMap((record) => createEnhancedUIOffer(record, offersService)),
          E.tap((uiOffer) =>
            E.sync(() => {
              // Keyed by the original, as every list is, not by the restoring revision.
              uiOffer.original_action_hash = offerHash;
              E.runSync(cache.invalidate(offerHash.toString()));
              // Back on the public lists, and its proposal back in the hREA mirror.
              eventEmitters.emitCreated(uiOffer);
            })
          ),
          E.asVoid,
          E.catchAll((error) => E.fail(OfferError.fromError(error, OFFER_CONTEXTS.DELETE_OFFER)))
        )
      )(setters);

    const archiveOffer = (offerHash: ActionHash): E.Effect<void, OfferError> =>
      withLoadingState(() =>
        pipe(
          offersService.archiveOffer(offerHash),
          E.tap(() =>
            E.sync(() => {
              // Remove from activeOffers array explicitly
              const activeIndex = activeOffers.findIndex(
                (o) =>
                  o.original_action_hash &&
                  o.original_action_hash.toString() === offerHash.toString()
              );
              if (activeIndex !== -1) {
                activeOffers.splice(activeIndex, 1);
              }

              // Also remove from the general offers array
              const existing = offers.find(
                (o) =>
                  o.original_action_hash &&
                  o.original_action_hash.toString() === offerHash.toString()
              );
              if (existing) {
                syncCacheToState(existing, 'remove');
              }

              // Invalidate the cache to ensure fresh data on next load
              E.runSync(cache.invalidate(offerHash.toString()));
            })
          ),
          E.tap(() => E.sync(() => eventEmitters.emitDeleted(offerHash))),
          E.asVoid,
          E.catchAll((error) => E.fail(OfferError.fromError(error, OFFER_CONTEXTS.ARCHIVE_OFFER)))
        )
      )(setters);

    // ===== SPECIALIZED QUERY OPERATIONS =====

    const getUserOffers = (userHash: ActionHash): E.Effect<UIOffer[], OfferError> =>
      offerEntityFetcher(
        () =>
          pipe(
            offersService.getUserOffersRecords(userHash),
            E.flatMap((records) =>
              E.all(records.map((record) => createEnhancedUIOffer(record, offersService)))
            ),
            E.tap((uiOffers) =>
              E.sync(() => {
                uiOffers.forEach((uiOffer) => {
                  const offerHash = uiOffer.original_action_hash;
                  if (offerHash) {
                    E.runSync(cache.set(offerHash.toString(), uiOffer));
                    syncCacheToState(uiOffer, 'add');
                  }
                });
              })
            ),
            E.catchAll((error) =>
              E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_USER_OFFERS))
            )
          ),
        {
          targetArray: offers,
          errorContext: OFFER_CONTEXTS.GET_USER_OFFERS,
          setters
        }
      );

    const getUserActiveOffers = (userHash: ActionHash): E.Effect<UIOffer[], OfferError> =>
      offerEntityFetcher(
        () =>
          pipe(
            offersService.getUserActiveOffersRecords(userHash),
            E.flatMap((records) =>
              E.all(records.map((record) => createEnhancedUIOffer(record, offersService)))
            ),
            E.tap((uiOffers) =>
              E.sync(() => {
                // Clear and replace active offers
                activeOffers.length = 0;
                uiOffers.forEach((uiOffer) => {
                  const offerHash = uiOffer.original_action_hash;
                  if (offerHash) {
                    E.runSync(cache.set(offerHash.toString(), uiOffer));
                    activeOffers.push(uiOffer);
                  }
                });
              })
            ),
            E.catchAll((error) =>
              E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_USER_ACTIVE_OFFERS))
            )
          ),
        {
          targetArray: activeOffers,
          errorContext: OFFER_CONTEXTS.GET_USER_ACTIVE_OFFERS,
          setters
        }
      );

    const getUserRemovedOffers = (userHash: ActionHash): E.Effect<UIOffer[], OfferError> =>
      pipe(
        offersService.getUserRemovedOffersRecords(userHash),
        E.flatMap((records) =>
          E.all(records.map((record) => createEnhancedUIOffer(record, offersService)))
        ),
        E.catchAll((error) =>
          E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_USER_ARCHIVED_OFFERS))
        )
      );

    const getUserArchivedOffers = (userHash: ActionHash): E.Effect<UIOffer[], OfferError> =>
      offerEntityFetcher(
        () =>
          pipe(
            offersService.getUserArchivedOffersRecords(userHash),
            E.flatMap((records) =>
              E.all(records.map((record) => createEnhancedUIOffer(record, offersService)))
            ),
            E.tap((uiOffers) =>
              E.sync(() => {
                // Clear and replace archived offers
                archivedOffers.length = 0;
                uiOffers.forEach((uiOffer) => {
                  const offerHash = uiOffer.original_action_hash;
                  if (offerHash) {
                    E.runSync(cache.set(offerHash.toString(), uiOffer));
                    archivedOffers.push(uiOffer);
                  }
                });
              })
            ),
            E.catchAll((error) =>
              E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_USER_ARCHIVED_OFFERS))
            )
          ),
        {
          targetArray: archivedOffers,
          errorContext: OFFER_CONTEXTS.GET_USER_ARCHIVED_OFFERS,
          setters
        }
      );

    const getOrganizationOffers = (organizationHash: ActionHash): E.Effect<UIOffer[], OfferError> =>
      offerEntityFetcher(
        () =>
          pipe(
            offersService.getOrganizationOffersRecords(organizationHash),
            E.flatMap((records) =>
              E.all(records.map((record) => createEnhancedUIOffer(record, offersService)))
            ),
            E.tap((uiOffers) =>
              E.sync(() => {
                uiOffers.forEach((uiOffer) => {
                  const offerHash = uiOffer.original_action_hash;
                  if (offerHash) {
                    E.runSync(cache.set(offerHash.toString(), uiOffer));
                    syncCacheToState(uiOffer, 'add');
                  }
                });
              })
            ),
            E.catchAll((error) =>
              E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_ORGANIZATION_OFFERS))
            )
          ),
        {
          targetArray: offers,
          errorContext: OFFER_CONTEXTS.GET_ORGANIZATION_OFFERS,
          setters
        }
      );

    const getMyListings = (userHash: ActionHash): E.Effect<UIOffer[], OfferError> =>
      offerEntityFetcher(
        () =>
          pipe(
            offersService.getMyListings(userHash),
            E.flatMap((records) =>
              E.all(records.map((record) => createEnhancedUIOffer(record, offersService)))
            ),
            E.tap((uiOffers) =>
              E.sync(() => {
                uiOffers.forEach((uiOffer) => {
                  const offerHash = uiOffer.original_action_hash;
                  if (offerHash) {
                    E.runSync(cache.set(offerHash.toString(), uiOffer));
                    syncCacheToState(uiOffer, 'add');
                  }
                });
              })
            ),
            E.catchAll((error) =>
              E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_MY_LISTINGS))
            )
          ),
        {
          targetArray: offers,
          errorContext: OFFER_CONTEXTS.GET_MY_LISTINGS,
          setters
        }
      );

    const getLatestOffer = (originalActionHash: ActionHash): E.Effect<UIOffer | null, OfferError> =>
      withLoadingState(() =>
        pipe(
          offersService.getLatestOfferRecord(originalActionHash),
          E.flatMap((record) => {
            if (!record) return E.succeed(null);
            // Use enhanced creation to fetch related data (service types, medium of exchange, creator)
            return pipe(
              createEnhancedUIOffer(record, offersService),
              E.map((entity) => {
                // Preserve the original creation hash — the returned record may be an update
                // record whose hash differs from the original. Without this, repeated edits
                // would pass the wrong original_action_hash to updateOffer.
                entity.original_action_hash = originalActionHash;
                return entity;
              })
            );
          }),
          E.catchAll((error) =>
            E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_LATEST_OFFER))
          )
        )
      )(setters);

    const getOffersByTag = (tag: string): E.Effect<UIOffer[], OfferError> =>
      offerEntityFetcher(
        () =>
          pipe(
            offersService.getOffersByTag(tag),
            E.flatMap((records) =>
              E.all(records.map((record) => createEnhancedUIOffer(record, offersService)))
            ),
            E.tap((uiOffers) =>
              E.sync(() => {
                uiOffers.forEach((uiOffer) => {
                  const offerHash = uiOffer.original_action_hash;
                  if (offerHash) {
                    E.runSync(cache.set(offerHash.toString(), uiOffer));
                    syncCacheToState(uiOffer, 'add');
                  }
                });
              })
            ),
            E.catchAll((error) =>
              E.fail(OfferError.fromError(error, OFFER_CONTEXTS.GET_OFFERS_BY_TAG))
            )
          ),
        {
          targetArray: offers,
          errorContext: OFFER_CONTEXTS.GET_OFFERS_BY_TAG,
          setters
        }
      );

    const hasActiveOffers = (): E.Effect<boolean, OfferError> =>
      pipe(
        getActiveOffers(),
        E.map((offers) => offers.length > 0),
        E.catchAll((error) => {
          const errorMessage = String(error);
          if (errorMessage.includes('Client not connected')) {
            console.warn('Holochain client not connected, assuming no offers exist');
            return E.succeed(false);
          }
          return E.fail(OfferError.fromError(error, OFFER_CONTEXTS.CHECK_OFFERS_EXIST));
        })
      );

    // ===== STORE INTERFACE =====

    return {
      get offers() {
        return offers;
      },
      get activeOffers() {
        return activeOffers;
      },
      get archivedOffers() {
        return archivedOffers;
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
      getOffer,
      getListingType,
      getLatestOffer,
      getActiveOffers,
      getArchivedOffers,
      getUserOffers,
      getUserActiveOffers,
      getUserArchivedOffers,
      getUserRemovedOffers,
      getOrganizationOffers,
      getMyListings,
      createOffer,
      updateOffer,
      removeOffer,
      restoreOffer,
      archiveOffer,
      getOffersByTag,
      hasActiveOffers,
      invalidateCache
    };
  });

// ============================================================================
// STORE INSTANCE MANAGEMENT
// ============================================================================

const offersStore: OffersStore = pipe(
  createOffersStore(),
  E.provide(OffersServiceLive),
  E.provide(CacheServiceLive),
  E.provide(HolochainClientServiceLive),
  E.runSync
);

export default offersStore;
