<script lang="ts">
  import { pageTitle } from '$lib/utils/page-title';
  import { getModalStore, getToastStore, type ModalComponent } from '@skeletonlabs/skeleton';
  import PromptModal from '$lib/components/shared/dialogs/PromptModal.svelte';
  import { reasonFrom } from '$lib/utils/listing-removal';
  import { escapeHtml } from '$lib/utils/safe-html';
  import { paths } from '$lib/paths';
  import { formatDate } from '$lib/utils';
  import { RETIREMENT_GRACE_DAYS } from '$lib/utils/retirement';
  import {
    retiredListings,
    removeRetiredListing,
    type RetiredGroup,
    type RetiredListing
  } from '$lib/composables/domain/catalogue/useRetirement.svelte';

  /**
   * Listings that still name a retired service type or medium of exchange (Sam, 31
   * December). Their authors are told on the listing and given 14 days to archive them;
   * after that, or earlier with a reason, an administrator or steward removes them here.
   */
  const modalStore = getModalStore();
  const toastStore = getToastStore();
  const promptModal: ModalComponent = { ref: PromptModal };

  let groups: RetiredGroup[] = $state([]);
  let loading = $state(true);
  let problem: string | null = $state(null);
  let busy = $state(false);

  async function load() {
    loading = true;
    problem = null;
    try {
      groups = await retiredListings();
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load();
  });

  function remove(group: RetiredGroup, listing: RetiredListing) {
    const early = group.graceEnds.getTime() > Date.now();
    modalStore.trigger({
      type: 'component',
      component: promptModal,
      meta: {
        id: 'remove-retired-listing',
        message: `Remove "${escapeHtml(listing.title)}"? It names ${group.kind.toLowerCase()} "${escapeHtml(group.name)}", retired on ${formatDate(group.retiredAt)}.${early ? ` Its author has until ${formatDate(group.graceEnds)} to archive it.` : ''} It leaves every public list and is kept, with who removed it and why. It can be restored.`,
        inputs: [
          {
            name: 'reason',
            label: 'Reason',
            type: 'text',
            placeholder: `Names a retired ${group.kind.toLowerCase()}`,
            required: true
          }
        ]
      },
      response: (response: { data: FormData } | undefined) => {
        const reason = response ? reasonFrom(response.data) : null;
        if (reason) void removeNow(listing, reason);
      }
    });
  }

  async function removeNow(listing: RetiredListing, reason: string) {
    busy = true;
    try {
      await removeRetiredListing(listing, reason);
      toastStore.trigger({ message: 'Listing removed', background: 'variant-filled-success' });
      await load();
    } catch (e) {
      toastStore.trigger({
        message: `Couldn't remove it: ${e instanceof Error ? e.message : String(e)}`,
        background: 'variant-filled-error'
      });
    } finally {
      busy = false;
    }
  }

  const href = (listing: RetiredListing) =>
    listing.kind === 'Offer' ? paths.offerDetail(listing.hash) : paths.requestDetail(listing.hash);
</script>

<svelte:head>
  <title>{pageTitle('Retired items')}</title>
</svelte:head>

<section class="space-y-4">
  <h1 class="h1">Retired items</h1>
  <p class="text-surface-500 dark:text-surface-300">
    Active listings that still name a retired service type or medium of exchange. They take no new
    proposals, and their authors are asked to archive them within {RETIREMENT_GRACE_DAYS} days. You may
    remove one earlier, with a reason.
  </p>

  {#if loading}
    <p>Loading…</p>
  {:else if problem}
    <div class="alert variant-filled-error">
      <p>Couldn't read the retired items: {problem}</p>
      <button class="variant-filled btn btn-sm" onclick={load}>Retry</button>
    </div>
  {:else if groups.length === 0}
    <p data-testid="no-retired-listings">No active listing names a retired item.</p>
  {:else}
    {#each groups as group (group.item)}
      <div class="card space-y-2 p-4" data-testid="retired-group">
        <h2 class="h3">{group.kind}: {group.name}</h2>
        <p class="text-sm">
          Retired on {formatDate(group.retiredAt)}.
          {#if group.graceEnds.getTime() > Date.now()}
            Authors have until {formatDate(group.graceEnds)}.
          {:else}
            The {RETIREMENT_GRACE_DAYS} days ended on {formatDate(group.graceEnds)}.
          {/if}
        </p>
        <ul class="space-y-1">
          {#each group.listings as listing (listing.hash)}
            <li class="flex items-center justify-between gap-2">
              <a class="anchor" href={href(listing)}>{listing.kind}: {listing.title}</a>
              <button
                class="variant-filled-error btn btn-sm"
                onclick={() => remove(group, listing)}
                disabled={busy}>Remove</button
              >
            </li>
          {/each}
        </ul>
      </div>
    {/each}
  {/if}
</section>
