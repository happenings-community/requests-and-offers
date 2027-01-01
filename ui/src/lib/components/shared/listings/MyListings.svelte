<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { replaceState } from '$app/navigation';
  import requestsStore from '$lib/stores/requests.store.svelte';
  import offersStore from '$lib/stores/offers.store.svelte';
  import exchangesStore from '$lib/stores/exchanges.store.svelte';
  import usersStore from '$lib/stores/users.store.svelte';
  import { runEffect } from '$lib/utils/effect';
  import MyListingCard from './MyListingCard.svelte';
  import { removedListingsOf } from '$lib/utils/listing-removal';
  import {
    listingCounts,
    listingsFor,
    openingView,
    type ListingView,
    type MyListingSets
  } from '$lib/utils/my-listings';
  import { paths, readView } from '$lib/paths';
  import { encodeHashToBase64 } from '@holochain/client';
  import { retiredListingIds } from '$lib/composables/domain/catalogue/useRetirement.svelte';
  import { RETIREMENT_GRACE_DAYS } from '$lib/utils/retirement';

  /**
   * My Listings (#344), as the design system lays it out: count cards that
   * choose the view (active requests, active offers, archived, removed), then
   * the listings as managed cards.
   */
  let { userHash }: { userHash: Uint8Array } = $props();

  const VIEWS: { key: ListingView; label: string; icon: string; blurb: string; ring: string }[] = [
    {
      key: 'requests',
      label: 'Active requests',
      icon: '\u{1F4DD}',
      blurb: 'What you are asking for.',
      ring: 'ring-secondary-500'
    },
    {
      key: 'offers',
      label: 'Active offers',
      icon: '\u{1F4A1}',
      blurb: 'What you are offering.',
      ring: 'ring-warning-500'
    },
    {
      key: 'archived',
      label: 'Archived',
      icon: '\u{1F4E6}',
      blurb: 'Requests and offers you have archived.',
      ring: 'ring-surface-500'
    },
    {
      key: 'removed',
      label: 'Removed',
      icon: '\u{1F5D1}\u{FE0F}',
      blurb: 'Hidden from everyone else. You can restore them.',
      ring: 'ring-error-500'
    }
  ];

  /**
   * The view you last had is kept for this window (a light convenience, so a storage that
   * throws or comes back empty just opens Requests), and written into the address, so Back
   * from a listing returns to it.
   */
  const REMEMBERED = 'my-listings-view';
  function remembered(): string | null {
    try {
      return sessionStorage.getItem(REMEMBERED);
    } catch {
      return null;
    }
  }
  function choose(next: ListingView) {
    view = next;
    try {
      sessionStorage.setItem(REMEMBERED, next);
    } catch {
      // nothing to remember it in: the address still holds it
    }
    replaceState(paths.myListings({ view: next }), page.state);
  }

  let view = $state<ListingView>(openingView(readView(page.url), remembered()));
  let sets = $state<MyListingSets>({
    activeRequests: [],
    activeOffers: [],
    archivedRequests: [],
    archivedOffers: [],
    removedRequests: [],
    removedOffers: []
  });
  let loading = $state(true);
  let error = $state<string | null>(null);

  const canCreate = $derived(usersStore.currentUser?.status?.status_type === 'accepted');
  const counts = $derived(listingCounts(sets));
  const shown = $derived(listingsFor(view, sets));

  /**
   * Active listings that name a retired service type or medium (Sam, 31 December): they
   * take no new proposals, and their author is asked to archive them. Read once with the
   * lists; a failed read only leaves the notice out.
   */
  let retiredIds = $state<Set<string>>(new Set());
  const needsAttention = $derived(
    [
      ...sets.activeRequests.map((listing) => ({
        listing,
        href: paths.requestDetail(listing.original_action_hash)
      })),
      ...sets.activeOffers.map((listing) => ({
        listing,
        href: paths.offerDetail(listing.original_action_hash)
      }))
    ].filter(({ listing }) => retiredIds.has(encodeHashToBase64(listing.original_action_hash)))
  );

  async function load() {
    error = null;
    try {
      const [
        activeRequests,
        activeOffers,
        archivedRequests,
        archivedOffers,
        [removedRequests, removedOffers]
      ] = await Promise.all([
        runEffect(requestsStore.getUserActiveRequests(userHash)),
        runEffect(offersStore.getUserActiveOffers(userHash)),
        runEffect(requestsStore.getUserArchivedRequests(userHash)),
        runEffect(offersStore.getUserArchivedOffers(userHash)),
        runEffect(removedListingsOf(userHash))
      ]);
      sets = {
        activeRequests,
        activeOffers,
        archivedRequests,
        archivedOffers,
        removedRequests,
        removedOffers
      };
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    load();
    retiredListingIds()
      .then((ids) => (retiredIds = ids))
      .catch(() => {});
    // For where each interest's exchange stands. If this read fails, Send a
    // proposal shows where a status would have.
    runEffect(exchangesStore.loadMyExchanges()).catch(() => {});
  });

  const emptyText: Record<ListingView, string> = {
    requests: "You haven't posted any requests yet.",
    offers: "You haven't posted any offers yet.",
    archived: "You haven't archived anything.",
    removed: 'Nothing of yours has been removed.'
  };
</script>

<div class="space-y-6">
  <!-- Toggle buttons, not tabs: no arrow-key movement and no panel to point at -->
  <div class="grid gap-4 md:grid-cols-2 xl:grid-cols-4" role="group" aria-label="Listing views">
    {#each VIEWS as v (v.key)}
      <button
        class="card space-y-2 p-4 text-left transition-colors hover:bg-surface-100 dark:hover:bg-surface-700 {view ===
        v.key
          ? `ring-2 ${v.ring}`
          : ''}"
        aria-pressed={view === v.key}
        onclick={() => choose(v.key)}
      >
        <span class="flex items-start justify-between">
          <span class="text-2xl">{v.icon}</span>
          <span class="text-3xl font-bold">{loading ? '…' : counts[v.key]}</span>
        </span>
        <span class="h4 block">{v.label}</span>
        <span class="block text-sm text-surface-500">{v.blurb}</span>
      </button>
    {/each}
  </div>

  {#if needsAttention.length > 0}
    <div class="alert variant-soft-warning" data-testid="retired-listings">
      <div class="alert-message">
        <p>
          <span class="variant-filled-warning chip">Retired</span>
          {needsAttention.length === 1
            ? 'One of your listings names'
            : `${needsAttention.length} of your listings name`}
          a retired service type or medium of exchange, so takes no new proposals. Archive it, and post
          a new listing if you still want to; after {RETIREMENT_GRACE_DAYS} days an administrator may
          remove it.
        </p>
        <ul class="list-inside list-disc">
          {#each needsAttention as { listing, href } (href)}
            <li><a class="anchor" {href}>{listing.title}</a></li>
          {/each}
        </ul>
      </div>
    </div>
  {/if}

  {#if error}
    <div class="card space-y-3 p-6 text-center">
      <p>Couldn't load your listings.</p>
      <p class="text-sm text-surface-500">{error}</p>
      <button class="variant-filled-primary btn" onclick={load}>Try again</button>
    </div>
  {:else if loading}
    <p class="text-surface-500">Loading your listings...</p>
  {:else if shown.length === 0}
    <div class="card space-y-3 p-6 text-center">
      <p class="text-surface-500">{emptyText[view]}</p>
      {#if canCreate && view === 'requests'}
        <a href={paths.requestCreate()} class="variant-filled-secondary btn">Create a request</a>
      {:else if canCreate && view === 'offers'}
        <a href={paths.offerCreate()} class="variant-filled-warning btn">Create an offer</a>
      {/if}
    </div>
  {:else}
    <div class="grid grid-cols-1 gap-4 md:grid-cols-2">
      {#each shown as item (item.kind + item.listing.original_action_hash.toString())}
        <MyListingCard {item} onChanged={load} />
      {/each}
    </div>
  {/if}
</div>
