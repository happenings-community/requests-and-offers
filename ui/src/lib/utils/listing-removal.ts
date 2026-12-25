import type { ActionHash } from '@holochain/client';
import { Effect, type Effect as E } from 'effect';
import type { PromptModalMeta } from '$lib/types/ui';
import type { ListingType } from '$lib/types/holochain';
import offersStore from '$lib/stores/offers.store.svelte';
import requestsStore from '$lib/stores/requests.store.svelte';

/**
 * Removing and restoring a listing (ruling 51). Nothing on a chain is erased, so a listing
 * is never deleted: removing hides it from every public list and keeps it, with who removed
 * it and why, for its creator, who can restore a removal they made themselves. Someone
 * other than the creator (a coordinator for an organisation's listing, a moderator for any)
 * must give a reason, which validation checks too.
 */

export type ListingStatusAction = 'remove' | 'restore';

/** The prompt that asks for a reason, required unless the creator is acting. */
export function listingStatusPrompt(
  noun: 'offer' | 'request',
  action: ListingStatusAction,
  byCreator: boolean
): PromptModalMeta {
  return {
    id: `listing-${action}`,
    message:
      action === 'remove'
        ? `Remove this ${noun}? It leaves every public list and is kept, with who removed it and why. It can be restored.`
        : `Restore this ${noun} to active?`,
    inputs: [
      {
        name: 'reason',
        label: byCreator ? 'Reason (optional)' : 'Reason',
        type: 'text',
        placeholder: byCreator ? 'Why, if you would like to say' : 'Why (required)',
        required: !byCreator
      }
    ]
  };
}

/** The reason from the prompt's form, or null when left empty. */
export function reasonFrom(data: FormData | undefined): string | null {
  const reason = String(data?.get('reason') ?? '').trim();
  return reason === '' ? null : reason;
}

/** The store call that removes or restores a listing of either kind. */
export function changeListingStatus(
  kind: ListingType,
  action: ListingStatusAction,
  hash: ActionHash,
  reason: string | null
): E.Effect<void, unknown> {
  if (kind === 'Offer') {
    return action === 'remove'
      ? offersStore.removeOffer(hash, reason)
      : offersStore.restoreOffer(hash, reason);
  }
  return action === 'remove'
    ? requestsStore.removeRequest(hash, reason)
    : requestsStore.restoreRequest(hash, reason);
}

/** A member's removed listings of both kinds, for My Listings' Removed view. */
export function removedListingsOf(userHash: ActionHash) {
  return Effect.all(
    [requestsStore.getUserRemovedRequests(userHash), offersStore.getUserRemovedOffers(userHash)],
    { concurrency: 'unbounded' }
  );
}
