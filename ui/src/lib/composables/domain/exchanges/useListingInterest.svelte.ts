import { encodeHashToBase64, type ActionHash } from '@holochain/client';
import exchangesStore from '$lib/stores/exchanges.store.svelte';
import usersStore from '$lib/stores/users.store.svelte';
import { runEffect } from '$lib/utils/effect';
import { showToast } from '$lib/utils/toast';
import { reasonOf } from '$lib/utils/error-shape';
import { plainZomeError } from '$lib/utils/zome-refusals';
import { isUserApproved } from '$lib/utils';
import type { ListingType } from '$lib/types/holochain';
import type { UIInterest, UIUser } from '$lib/types/ui';
import { paths } from '$lib/paths';

/**
 * Interest on one listing: who registered it, whether I did, and the two writes
 * that change that. Registering interest is how a member says they are
 * interested; it is not a stand-in for a conversation and does not retract when
 * messaging lands (the boundary is in
 * `documentation/technical-specs/zomes/exchanges.md`).
 */

/** How often an owner's open listing re-reads who is interested (#588). */
export const INTEREST_POLL_MS = 15_000;

/** Oldest first. The network answers in no fixed order, and a row must not move when re-read. */
const byRegistration = (a: UIInterest, b: UIInterest): number =>
  a.created_at - b.created_at ||
  encodeHashToBase64(a.interest_hash).localeCompare(encodeHashToBase64(b.interest_hash));

/** Where a proposal against this interest is written. */
export function proposeHref(
  interest: UIInterest,
  listingHash: ActionHash,
  listingType: ListingType
): string {
  return paths.exchangePropose({
    listing: listingHash,
    type: listingType,
    interest: interest.interest_hash
  });
}

export interface UseListingInterestOptions {
  listingHash: () => ActionHash;
  listingType: () => ListingType;
  /** Called after interest is registered, when the author has contact details. */
  onRegistered?: () => void;
  /** True when there is contact information to open. */
  hasContactInfo?: () => boolean;
}

export function useListingInterest(options: UseListingInterestOptions) {
  const { listingHash, listingType, onRegistered, hasContactInfo } = options;

  let interests = $state<UIInterest[]>([]);
  const people = $state<Record<string, UIUser | null>>({});
  let loaded = $state(false);
  /** Why the interests could not be read. The door shows this, with a way to try again. */
  let loadError = $state<string | null>(null);
  let busy = $state(false);

  const me = $derived(usersStore.currentUser?.original_action_hash);
  /** Only an accepted member can register interest or propose; the zome refuses anyone else. */
  const canAct = $derived(isUserApproved(usersStore.currentUser));
  const isMine = (interest: UIInterest) => !!me && interest.user.toString() === me.toString();
  const mine = $derived(interests.find(isMine) ?? null);
  const others = $derived(interests.filter((i) => !isMine(i)));

  const personOf = (interest: UIInterest) => people[encodeHashToBase64(interest.user)];
  const hrefFor = (interest: UIInterest) => proposeHref(interest, listingHash(), listingType());

  function fail(e: unknown) {
    const { message, details } = plainZomeError(e);
    showToast(message, 'error', 8000, {
      label: 'Copy details',
      response: () => {
        navigator.clipboard?.writeText(details).catch(() => {});
      }
    });
  }

  /**
   * Read who is interested. **A failed read is shown, not toasted away:** a toast fades
   * and leaves the listing with no door at all, which reads as "nothing to do here".
   */
  async function load(): Promise<void> {
    loadError = null;
    const reading = read();
    const started = reads;
    try {
      await reading;
    } catch (e) {
      if (started === reads) loadError = reasonOf(e);
    }
  }

  // The reads started, so an answer overtaken by a newer read is dropped, and those still
  // without an answer. Not reactive: nothing renders them.
  let reads = 0;
  let pending = 0;
  /** The members whose profile was asked for and has not arrived. */
  const asking = new Set<string>();

  async function read(): Promise<void> {
    const started = ++reads;
    pending += 1;
    const answer = await runEffect(exchangesStore.getInterestsForListing(listingHash())).finally(
      () => (pending -= 1)
    );
    if (started !== reads) return;
    interests = [...answer].sort(byRegistration);
    loaded = true;
    loadError = null;
    await Promise.all(answer.map((interest) => meet(interest.user)));
  }

  /**
   * Reads who an interest is from. Until a profile arrives the page says "A member", and the
   * next read asks again: an interest can arrive before its author's profile, and one that
   * cannot be read hides nobody else's name.
   */
  async function meet(user: ActionHash): Promise<void> {
    const key = encodeHashToBase64(user);
    if (people[key] || asking.has(key)) return;
    asking.add(key);
    try {
      people[key] = await runEffect(usersStore.getUserByActionHash(user));
    } catch {
      // Named on a later read.
    } finally {
      asking.delete(key);
    }
  }

  /**
   * Re-reads the interests while the page stays open, so a new one shows without a reload
   * (#588), as an open exchange does. A failed re-read is quiet: the page keeps what it
   * shows and the next one tries again. A poll until signals replace it (#649). Returns the
   * function that stops it.
   */
  function watch(): () => void {
    const tick = () => {
      // One at a time: on a slow network, each re-read would overtake the one before it.
      if (!busy && pending === 0) void read().catch(() => {});
    };
    const interval = setInterval(tick, INTEREST_POLL_MS);
    window.addEventListener('focus', tick);
    return () => {
      clearInterval(interval);
      window.removeEventListener('focus', tick);
    };
  }

  async function register(): Promise<void> {
    busy = true;
    try {
      await runEffect(exchangesStore.createInterest(listingHash(), listingType()));
      await load();
      if (hasContactInfo?.() && onRegistered) onRegistered();
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }

  async function withdraw(): Promise<void> {
    const registered = mine;
    if (!registered) return;
    busy = true;
    try {
      await runEffect(exchangesStore.withdrawInterest(registered.interest_hash));
      showToast('Interest withdrawn', 'success');
      await load();
    } catch (e) {
      fail(e);
    } finally {
      busy = false;
    }
  }

  return {
    get interests() {
      return interests;
    },
    get mine() {
      return mine;
    },
    get others() {
      return others;
    },
    get loaded() {
      return loaded;
    },
    get loadError() {
      return loadError;
    },
    get busy() {
      return busy;
    },
    get me() {
      return me;
    },
    get canAct() {
      return canAct;
    },
    personOf,
    hrefFor,
    load,
    watch,
    register,
    withdraw
  };
}

export type ListingInterest = ReturnType<typeof useListingInterest>;
