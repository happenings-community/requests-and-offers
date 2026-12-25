<script lang="ts">
  import { encodeHashToBase64 } from '@holochain/client';
  import { getModalStore, getToastStore, type ModalComponent } from '@skeletonlabs/skeleton';
  import ConfirmModal from '$lib/components/shared/dialogs/ConfirmModal.svelte';
  import PromptModal from '$lib/components/shared/dialogs/PromptModal.svelte';
  import {
    changeListingStatus,
    listingStatusPrompt,
    reasonFrom,
    type ListingStatusAction
  } from '$lib/utils/listing-removal';
  import ServiceTypeTag from '$lib/components/service-types/ServiceTypeTag.svelte';
  import exchangesStore from '$lib/stores/exchanges.store.svelte';
  import offersStore from '$lib/stores/offers.store.svelte';
  import requestsStore from '$lib/stores/requests.store.svelte';
  import { useListingInterest } from '$lib/composables/domain/exchanges/useListingInterest.svelte';
  import { formatWhen, latestOnInterest, statusLabel } from '$lib/utils/exchange-ui';
  import { runEffect } from '$lib/utils/effect';
  import { getUserPictureUrl, queueAndReverseModal } from '$lib/utils';
  import type { ConfirmModalMeta } from '$lib/types/ui';
  import type { MyListing } from '$lib/utils/my-listings';
  import { paths } from '$lib/paths';
  import usersStore from '$lib/stores/users.store.svelte';
  import { getMyAgentPubKey } from '$lib/utils/holochain-client.utils';
  import { changedBySomeoneElse } from '$lib/utils/listing-authorship';
  import { EXCHANGE_STRINGS as S } from '$lib/strings/exchanges.strings';
  import { getFirstContact } from '$lib/extensions/first-contact';

  /**
   * One of my listings, as the design system's managed listing card (#344):
   * type, status and how it is delivered; title and description; service
   * types; View, Edit, Archive and Delete. The "N interested" chip opens the
   * card to show who is interested, with Create a proposal or where the exchange
   * on their interest stands.
   */
  let { item, onChanged }: { item: MyListing; onChanged: () => void } = $props();

  const modalStore = getModalStore();
  const toastStore = getToastStore();
  const confirmModal: ModalComponent = { ref: ConfirmModal };
  const promptModal: ModalComponent = { ref: PromptModal };

  const listing = $derived(item.listing);

  /**
   * Removed by a coordinator, steward or administrator, not by you on any of your
   * devices (ruling 71): only someone who could have removed it can restore it, so the
   * card says who removed it and offers no Restore. Read from the removal's own author,
   * which the record already carries (#692), so no extra read.
   */
  const removedBySomeoneElse = $derived.by(() => {
    if (!item.removed) return false;
    const mine = [...(usersStore.currentUser?.agents ?? [])];
    const me = getMyAgentPubKey();
    if (me) mine.push(me);
    return changedBySomeoneElse(listing.lastChangedBy, mine);
  });
  const hash = $derived(listing.original_action_hash);
  const isOffer = $derived(item.kind === 'Offer');
  const noun = $derived(isOffer ? 'offer' : 'request');
  const base = $derived(isOffer ? paths.offerDetail(hash) : paths.requestDetail(hash));
  const editHref = $derived(isOffer ? paths.offerEdit(hash) : paths.requestEdit(hash));

  const interest = useListingInterest({
    listingHash: () => hash,
    listingType: () => item.kind
  });
  const others = $derived(interest.others);
  // A member's first proposal goes through the notice messaging plugs in, as on a
  // listing's own page (ListingInterest); without messaging, a plain link.
  const firstContact = getFirstContact();
  const FirstContact = $derived(firstContact());
  let open = $state(false);
  let busy = $state(false);

  $effect(() => {
    hash;
    interest.load();
  });

  function confirm(message: string, confirmLabel: string, then: () => Promise<void>) {
    queueAndReverseModal(
      {
        type: 'component',
        component: confirmModal,
        meta: { message, confirmLabel, cancelLabel: 'Cancel' } as ConfirmModalMeta,
        response: (confirmed: boolean) => {
          if (confirmed) {
            modalStore.close();
            then();
          }
        }
      },
      modalStore
    );
  }

  async function act(run: () => Promise<unknown>, done: string, failed: string) {
    busy = true;
    try {
      await run();
      toastStore.trigger({ message: done, background: 'variant-filled-success' });
      onChanged();
    } catch (e) {
      toastStore.trigger({
        message: `${failed}: ${e instanceof Error ? e.message : String(e)}`,
        background: 'variant-filled-error'
      });
    } finally {
      busy = false;
    }
  }

  const archive = () =>
    confirm(`Are you sure you want to archive this ${noun}?`, 'Archive', () =>
      act(
        () =>
          isOffer
            ? runEffect(offersStore.archiveOffer(hash))
            : runEffect(requestsStore.archiveRequest(hash)),
        `${isOffer ? 'Offer' : 'Request'} archived`,
        `Couldn't archive this ${noun}`
      )
    );

  /**
   * Remove or restore, with a reason box (ruling 51). These are your own listings, so
   * the reason is yours to give or leave out. A removal by someone else (a coordinator,
   * a moderator) shows with their reason and no Restore: undoing it is theirs (ruling 71).
   */
  function changeStatus(action: ListingStatusAction) {
    queueAndReverseModal(
      {
        type: 'component',
        component: promptModal,
        meta: listingStatusPrompt(noun, action, true),
        response: (response: { data: FormData } | undefined) => {
          if (!response) return;
          modalStore.close();
          const reason = reasonFrom(response.data);
          act(
            () => runEffect(changeListingStatus(item.kind, action, hash, reason)),
            `${isOffer ? 'Offer' : 'Request'} ${action === 'remove' ? 'removed' : 'restored'}`,
            `Couldn't ${action} this ${noun}`
          );
        }
      },
      modalStore
    );
  }

  const remove = () => changeStatus('remove');
  const restore = () => changeStatus('restore');
</script>

<div class="card flex flex-col gap-3 p-4" data-testid="my-listing-card">
  <div class="flex flex-wrap items-center gap-2 text-sm">
    <span class="badge {isOffer ? 'variant-filled-warning' : 'variant-filled-secondary'}"
      >{isOffer ? '💡 Offer' : '📝 Request'}</span
    >
    {#if item.removed}
      <span class="variant-soft-error badge" data-testid="removed-badge">Removed</span>
    {:else if item.archived}
      <span class="variant-soft-warning badge">Archived</span>
    {:else}
      <span class="variant-soft-success badge">Active</span>
    {/if}
    <span class="text-surface-500"
      >{listing.interaction_type === 'InPerson' ? 'In person' : 'Virtual'}</span
    >
    {#if interest.loaded && others.length > 0}
      <button
        type="button"
        class="variant-filled-primary badge ml-auto"
        aria-expanded={open}
        onclick={() => (open = !open)}
        data-testid="interested-chip">{others.length} interested</button
      >
    {/if}
  </div>

  {#if item.removed}
    {#if removedBySomeoneElse}
      <p class="text-sm text-surface-600 dark:text-surface-300" data-testid="removed-by-other">
        Removed by a coordinator or moderator. It can't be restored from here; if what it was
        removed for no longer applies, post a new {noun}.
      </p>
    {/if}
    {#if listing.status_reason}
      <p class="text-sm text-surface-600 dark:text-surface-300" data-testid="removed-reason">
        Reason: {listing.status_reason}
      </p>
    {/if}
  {/if}

  <h3 class="h4"><a class="hover:underline" href={base}>{listing.title}</a></h3>
  {#if listing.description}
    <p class="line-clamp-2 text-sm text-surface-600 dark:text-surface-300">
      {listing.description}
    </p>
  {/if}
  {#if listing.service_type_hash}
    <div class="flex flex-wrap gap-1">
      <ServiceTypeTag serviceTypeActionHash={listing.service_type_hash} />
    </div>
  {/if}

  {#if open && others.length > 0}
    <ul
      class="space-y-2 border-t border-surface-300 pt-3 text-sm dark:border-surface-600"
      data-testid="interested-members"
    >
      {#each others as person (encodeHashToBase64(person.interest_hash))}
        {@const who = interest.personOf(person)}
        {@const exchange = latestOnInterest(person.interest_hash, exchangesStore.exchanges)}
        <li class="flex flex-wrap items-center gap-2">
          <img
            src={who ? getUserPictureUrl(who) : '/default_avatar.webp'}
            alt=""
            class="h-6 w-6 rounded-full bg-surface-200 object-cover"
          />
          <a class="anchor" href={paths.userProfile(person.user)}>{who?.name ?? 'A member'}</a>
          <span class="text-surface-500">{formatWhen(person.created_at)}</span>
          {#if exchange}
            <a
              class="variant-soft-surface btn btn-sm ml-auto"
              href={paths.exchangeDetail(exchange.agreement_hash)}>{statusLabel(exchange)} &rarr;</a
            >
          {:else if interest.canAct}
            {#if FirstContact}
              <FirstContact
                kind="proposal"
                href={interest.hrefFor(person)}
                label={S.listing.makeProposal}
                name={who?.name}
                classes="variant-filled-primary btn btn-sm ml-auto"
              />
            {:else}
              <a class="variant-filled-primary btn btn-sm ml-auto" href={interest.hrefFor(person)}
                >{S.listing.makeProposal}</a
              >
            {/if}
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if interest.loadError}
    <p class="text-xs text-surface-500" data-testid="interested-members-failed">
      Couldn't check who is interested.
      <button type="button" class="anchor" onclick={() => interest.load()}>Try again</button>
    </p>
  {/if}

  <div class="mt-auto flex flex-wrap gap-2">
    <a class="variant-ghost-surface btn btn-sm" href={base}>View</a>
    {#if item.removed}
      {#if !removedBySomeoneElse}
        <button class="variant-ghost-success btn btn-sm" onclick={restore} disabled={busy}
          >Restore</button
        >
      {/if}
    {:else if !item.archived}
      <a class="variant-ghost-surface btn btn-sm" href={editHref}>Edit</a>
      <button class="variant-ghost-warning btn btn-sm" onclick={archive} disabled={busy}
        >Archive</button
      >
    {/if}
    {#if !item.removed}
      <button class="variant-ghost-error btn btn-sm" onclick={remove} disabled={busy}>Remove</button
      >
    {/if}
  </div>
</div>
