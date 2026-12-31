import { encodeHashToBase64, type ActionHash, type Record } from '@holochain/client';
import { Effect as E } from 'effect';
import holochainClientService from '$lib/services/HolochainClientService.svelte';
import { decodeRecord } from '$lib/utils';
import { changeListingStatus } from '$lib/utils/listing-removal';
import { graceEndsAt, retirementNotice, type RetiredItemListings } from '$lib/utils/retirement';
import type { ListingType } from '$lib/types/holochain';

/**
 * Reads for a retired service type or medium of exchange (#687 review, point 2): the
 * notice a listing's author sees, and the review list administrators and stewards work
 * through. Plain promises, so the pages that use them run no Effect of their own.
 */

async function call<T>(
  zome: 'service_types' | 'mediums_of_exchange' | 'offers' | 'requests',
  fn: string,
  payload: unknown
): Promise<T> {
  await holochainClientService.waitForConnection();
  return (await holochainClientService.callZome(zome, fn, payload)) as T;
}

/** The notice for a listing's author, or null when nothing it names is retired. */
export async function listingRetirementNotice(
  serviceType: ActionHash | null | undefined,
  mediums: ActionHash[]
): Promise<string | null> {
  const serviceTypeRetired = serviceType
    ? (await call<string>('service_types', 'get_service_type_status', serviceType)) === 'retired'
    : false;
  const states = await Promise.all(
    mediums.map((m) => call<string>('mediums_of_exchange', 'get_medium_of_exchange_status', m))
  );
  return retirementNotice(serviceTypeRetired, states.filter((s) => s === 'retired').length);
}

/** One listing naming a retired item, as the review list shows it. */
export type RetiredListing = { kind: ListingType; hash: ActionHash; title: string };

/** One retired item, its name, when its grace period ends, and the listings naming it. */
export type RetiredGroup = {
  kind: 'Service type' | 'Medium of exchange';
  item: ActionHash;
  name: string;
  retiredAt: Date;
  graceEnds: Date;
  listings: RetiredListing[];
};

async function nameOf(
  zome: 'service_types' | 'mediums_of_exchange',
  item: ActionHash
): Promise<string> {
  const fn =
    zome === 'service_types'
      ? 'get_latest_service_type_record'
      : 'get_latest_medium_of_exchange_record';
  const record = await call<Record | null>(zome, fn, item);
  return record ? (decodeRecord<{ name?: string }>(record).name ?? 'Unnamed') : 'Unreadable';
}

async function titleOf(kind: ListingType, hash: ActionHash): Promise<string> {
  const [zome, fn] =
    kind === 'Offer'
      ? (['offers', 'get_latest_offer_record'] as const)
      : (['requests', 'get_latest_request_record'] as const);
  const record = await call<Record | null>(zome, fn, hash);
  return record ? (decodeRecord<{ title?: string }>(record).title ?? 'Untitled') : 'Unreadable';
}

/** Every retired item with active listings still naming it, service types first. */
export async function retiredListings(): Promise<RetiredGroup[]> {
  const sources = [
    ['Service type', 'service_types', 'get_listings_naming_retired_service_types'],
    ['Medium of exchange', 'mediums_of_exchange', 'get_listings_naming_retired_mediums_of_exchange']
  ] as const;
  const groups: RetiredGroup[] = [];
  for (const [kind, zome, fn] of sources) {
    for (const entry of await call<RetiredItemListings[]>(zome, fn, null)) {
      const listings: RetiredListing[] = [
        ...entry.offers.map((hash) => ({ kind: 'Offer' as ListingType, hash })),
        ...entry.requests.map((hash) => ({ kind: 'Request' as ListingType, hash }))
      ].map((l) => ({ ...l, title: '' }));
      for (const listing of listings) listing.title = await titleOf(listing.kind, listing.hash);
      groups.push({
        kind,
        item: entry.item,
        name: await nameOf(zome, entry.item),
        retiredAt: new Date(entry.retired_at / 1000),
        graceEnds: graceEndsAt(entry.retired_at),
        listings
      });
    }
  }
  return groups;
}

/** The originals of every listing that names a retired item, base64, for a quick lookup. */
export async function retiredListingIds(): Promise<Set<string>> {
  const ids = new Set<string>();
  for (const [zome, fn] of [
    ['service_types', 'get_listings_naming_retired_service_types'],
    ['mediums_of_exchange', 'get_listings_naming_retired_mediums_of_exchange']
  ] as const) {
    for (const entry of await call<RetiredItemListings[]>(zome, fn, null)) {
      for (const hash of [...entry.offers, ...entry.requests]) ids.add(encodeHashToBase64(hash));
    }
  }
  return ids;
}

/** Removes a listing from the review list, with the reason a moderator must give. */
export function removeRetiredListing(listing: RetiredListing, reason: string): Promise<void> {
  return E.runPromise(
    changeListingStatus(listing.kind, 'remove', listing.hash, reason) as E.Effect<void, unknown>
  );
}
