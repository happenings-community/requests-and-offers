<script lang="ts">
  import { timeframeLabel } from '$lib/utils/timeframe';
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { decodeHashFromBase64 } from '@holochain/client';
  import ReachPerson from '$lib/components/exchanges/ReachPerson.svelte';
  import { useExchangeDetails } from '$lib/composables/domain/exchanges/useExchangeDetails.svelte';
  import {
    CLOSURE_LABEL,
    closureOf,
    counterpartyOf,
    exchangeState,
    isProposal,
    statusLabel,
    exchangeStatusVariant,
    formatWhen,
    termLabel
  } from '$lib/utils/exchange-ui';
  import type { ReviewInDHT } from '$lib/types/holochain';
  import { paths, readOrigin, routeBack } from '$lib/paths';
  import { getBackToChat } from '$lib/extensions/back-to-chat';
  import { getModalStore, type ModalComponent } from '@skeletonlabs/skeleton';
  import ConfirmModal from '$lib/components/shared/dialogs/ConfirmModal.svelte';
  import type { ConfirmModalMeta } from '$lib/types/ui';
  import { EXCHANGE_STRINGS, fill } from '$lib/strings/exchanges.strings';
  import { escapeHtml } from '$lib/utils/safe-html';
  import { pageTitle } from '$lib/utils/page-title';

  const agreementHash = $derived.by(() => {
    try {
      return page.params.id ? decodeHashFromBase64(page.params.id) : null;
    } catch {
      return null;
    }
  });

  const details = useExchangeDetails({ agreementHash: () => agreementHash });

  const exchange = $derived(details.exchange);
  const other = $derived(details.other);
  const listingTitle = $derived(details.listingTitle);
  const listingHref = $derived(details.listingHref);
  const loadError = $derived(details.loadError);
  const busy = $derived(details.busy);
  const me = $derived(details.me);
  const role = $derived(details.role);
  const iWroteIt = $derived(details.iWroteIt);
  const myDone = $derived(details.myDone);
  const theirDone = $derived(details.theirDone);
  const myReview = $derived(details.myReview);
  const myReviewText = $derived(details.myReviewText);
  const theirReviewText = $derived(details.theirReviewText);

  const { accept, complete, review } = details;

  const S = EXCHANGE_STRINGS.detail;
  const modalStore = getModalStore();
  const confirmModal: ModalComponent = { ref: ConfirmModal };

  /**
   * Decline, Withdraw and Cancel are final, so each asks first through the app's
   * ConfirmModal, as archiving a listing does. The note stays in its field while the
   * dialog is open, so it goes with the write.
   */
  function confirmThen(message: string, confirmLabel: string, run: () => Promise<unknown>) {
    modalStore.trigger({
      type: 'component',
      component: confirmModal,
      meta: {
        // The dialog renders its message as HTML (`safeHtml`), and a name is the other
        // member's own text, so it goes in escaped, as every other dialog's names do.
        message: fill(message, { name: escapeHtml(other?.name ?? 'them') }),
        confirmLabel,
        cancelLabel: S.confirm.keep
      } as ConfirmModalMeta,
      response: (confirmed: boolean) => {
        if (confirmed) void run();
      }
    });
  }

  const decline = () => confirmThen(S.confirm.decline, S.confirm.declineLabel, details.decline);
  const withdraw = () => confirmThen(S.confirm.withdraw, S.confirm.withdrawLabel, details.withdraw);
  const cancel = () => confirmThen(S.confirm.cancel, S.confirm.cancelLabel, details.cancel);

  /** Opens the counter page. Nothing is declined until the counter is sent there. */
  async function counter() {
    const href = await details.counter();
    if (href) await goto(href);
  }

  $effect(() => {
    details.initialize();
  });

  /**
   * Where Back goes, and what it says.
   *
   * An exchange opened from a conversation belongs to that conversation; opened from My
   * Exchanges it does not, and the page keeps its own Back.
   */
  const back = $derived(routeBack(readOrigin(page.url), paths.exchanges()));

  /**
   * Whether this page was reached from a conversation is its own to decide, and it reads
   * that from the marker in its address. Saying so, and addressing the conversation, is
   * not: that sentence is written in one place, and this asks for it. Nothing plugged in
   * means this network has no conversations, so there was nowhere to arrive from and the
   * page's own Back is the only one.
   */
  const pluggedBack = getBackToChat();
  const BackToChat = $derived(pluggedBack());

  // Keep the exchange current while it is open, so the other member's moves
  // show without a reload (#334). Stops itself once nothing more can happen.
  onMount(() => details.watch());
</script>

<svelte:head>
  <title>{pageTitle(listingTitle ? `Exchange: ${listingTitle}` : 'Exchange')}</title>
</svelte:head>

{#snippet reviewCard(label: string, r: (ReviewInDHT & { created_at: number }) | undefined)}
  <!-- A member's comment, so a long word wraps (inherited by every line in the card). -->
  <div class="card space-y-1 p-4 [overflow-wrap:anywhere]" data-testid="review-card">
    <p class="font-semibold">{label}</p>
    {#if r}
      <p>{'*'.repeat(r.rating)}{'.'.repeat(5 - r.rating)} {r.rating} of 5</p>
      <p class="text-sm text-surface-500">
        {r.on_time ? 'On time' : 'Not on time'}. {r.as_agreed ? 'As agreed' : 'Not as agreed'}.
      </p>
      {#if r.comment}<p class="text-sm">{r.comment}</p>{/if}
    {:else}
      <p class="text-sm text-surface-500">Not yet given.</p>
    {/if}
  </div>
{/snippet}

<section class="container mx-auto max-w-reading space-y-6 p-4">
  <div class="flex items-center justify-between">
    <!--
      Reached from a conversation, Back goes to the conversation and says whose it is;
      reached any other way, this page keeps the Back it had. One rule, one link, so the
      wording and the destination cannot disagree.
    -->
    <div class="flex flex-wrap items-center gap-2">
      {#if back.wording === 'conversation' && BackToChat}
        <BackToChat counterparty={back.counterparty} classes="variant-soft btn btn-sm" />
      {:else}
        <button class="variant-soft btn btn-sm" onclick={() => goto(paths.exchanges())}>
          Back to exchanges
        </button>
      {/if}
      <!--
        Wherever an exchange appears, there is a way to the chat it belongs to. Reached
        from a conversation, Back already goes there, so a second link to the same place
        would only be noise.
      -->
      {#if back.wording !== 'conversation' && exchange && me}
        <ReachPerson person={counterpartyOf(exchange, me)} context="exchange" />
      {/if}
    </div>
  </div>

  {#if loadError}
    <div class="alert variant-filled-error">{loadError}</div>
  {:else if !exchange}
    <p class="text-surface-500">Loading the exchange...</p>
  {:else}
    {@const a = exchange.agreement}
    {@const state = exchangeState(exchange)}
    {@const closure = closureOf(exchange)}
    {#if details.stale}
      <p class="text-sm text-surface-500" role="status">
        Can't reach the network just now. Showing the last update; this page keeps trying.
      </p>
    {/if}
    <header class="space-y-2">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <h1 class="h2"><a class="anchor" href={listingHref}>{listingTitle || '...'}</a></h1>
        <span class="badge {exchangeStatusVariant(exchange.status)}">
          {statusLabel(exchange)}
        </span>
      </div>
      <p class="text-surface-500">
        With
        <a class="anchor" href={paths.userProfile(counterpartyOf(exchange, me))}>
          {other?.name ?? 'a member'}
        </a>. You are the {role ?? 'observer'}. Written up on {formatWhen(exchange.created_at)}
        {iWroteIt ? 'by you' : `by ${other?.name ?? 'them'}`}.
      </p>
    </header>

    <div class="grid gap-4 md:grid-cols-2">
      <div class="card space-y-1 p-4">
        <p class="text-xs uppercase tracking-wide text-surface-500">
          {role === 'provider' ? 'You provide' : 'They provide'}
        </p>
        <p class="font-semibold">{termLabel(a.primary)}</p>
      </div>
      <div class="card space-y-1 p-4">
        <p class="text-xs uppercase tracking-wide text-surface-500">
          {role === 'provider' ? 'You receive' : 'They receive'}
        </p>
        <p class="font-semibold">{termLabel(a.reciprocal)}</p>
        {#if a.medium}<p class="text-sm text-surface-500">via {a.medium}</p>{/if}
      </div>
    </div>

    <!-- When (a timeframe, typed since #380, so always there), and the members' own
         terms. A long word in the terms wraps. -->
    <div class="card space-y-2 p-4 [overflow-wrap:anywhere]" data-testid="agreement-words">
      <p>
        <span class="font-semibold">When:</span>
        {timeframeLabel(a.delivery_timeframe)}
      </p>
      {#if a.terms}
        <p class="text-xs uppercase tracking-wide text-surface-500">
          {isProposal(state) ? 'Proposal' : 'Agreement'}
        </p>
        <p class="whitespace-pre-line">{a.terms}</p>
      {/if}
    </div>

    {#if closure}
      <!-- A decline or cancellation can carry a member's note, so a long word wraps. -->
      <div class="alert variant-soft-surface [overflow-wrap:anywhere]" data-testid="closure">
        <p>{CLOSURE_LABEL[closure.kind]} on {formatWhen(closure.at)}.</p>
        {#if closure.note}<p class="text-sm">{closure.note}</p>{/if}
      </div>
    {/if}

    {#if role && state !== 'withdrawn' && state !== 'declined' && state !== 'cancelled'}
      <div class="card space-y-3 p-4">
        {#if state === 'proposed'}
          {#if exchange.revised}
            <!--
              The listing, or the offer named as the return, changed after this proposal
              was made (Sam, 31 December): the terms need agreeing again, so the zome takes
              a decline or a withdrawal and nothing else.
            -->
            <p data-testid="revised">
              <span class="variant-soft-warning chip">Revised</span>
              The listing or the offer named as the return has changed since this proposal was made.
              To agree on the new terms, {iWroteIt ? 'withdraw it' : 'decline it'} and propose again.
            </p>
          {/if}
          {#if iWroteIt}
            {#if !exchange.revised}
              <p>Waiting for {other?.name ?? 'them'} to accept, counter or decline.</p>
            {/if}
            <button class="variant-ghost-surface btn btn-sm" onclick={withdraw} disabled={busy}>
              Withdraw proposal
            </button>
          {:else}
            <!--
              No Discuss here: the one way to reach the other person is the control at the
              top of the page, Go to chat where this network has messaging and Contact
              where it has not. A second door beside the actions showed both at once.
            -->
            {#if !exchange.revised}
              <p>
                {other?.name ?? 'They'} sent this proposal. Accept it to form the agreement, counter
                with your own, or decline.
              </p>
              <div class="flex flex-wrap gap-2">
                <button class="variant-filled-secondary btn" onclick={counter} disabled={busy}
                  >Counter</button
                >
                <button class="variant-filled-primary btn" onclick={accept} disabled={busy}
                  >Accept and form agreement</button
                >
              </div>
            {/if}
            <!--
              The note goes with Decline alone (Sam, 5 November). It sat above all three
              buttons as "A note, if declining", so a note typed before Accept was written
              to the record and shown nowhere. A declined exchange shows its note above.
            -->
            <details class="mt-2">
              <summary class="cursor-pointer text-sm text-surface-500"
                >Decline this proposal</summary
              >
              <div class="mt-2 space-y-2">
                <textarea
                  class="textarea"
                  rows="2"
                  bind:value={details.note}
                  placeholder="Why, briefly"
                  data-testid="decline-note"
                ></textarea>
                <button class="variant-ghost-error btn btn-sm" onclick={decline} disabled={busy}
                  >Decline</button
                >
              </div>
            </details>
          {/if}
        {:else if state === 'agreed' || state === 'partlyDone'}
          {#if myDone}
            <p>You have marked your part done. Waiting for {other?.name ?? 'them'}.</p>
          {:else}
            <p>
              {#if theirDone}{other?.name ?? 'They'} has marked their part done.{/if}
              Mark yours when it is.
            </p>
            <button class="variant-filled-primary btn" onclick={complete} disabled={busy}>
              Mark my part done
            </button>
          {/if}
          <details class="mt-2">
            <summary class="cursor-pointer text-sm text-surface-500">Cancel this agreement</summary>
            <div class="mt-2 space-y-2">
              <textarea
                class="textarea"
                rows="2"
                bind:value={details.note}
                placeholder="Why, briefly"
              ></textarea>
              <button class="variant-ghost-error btn btn-sm" onclick={cancel} disabled={busy}>
                Cancel agreement
              </button>
            </div>
          </details>
        {:else if state === 'awaitingReviews'}
          {#if myReview}
            <p>Thanks for your review. Waiting for {other?.name ?? 'them'} to review.</p>
          {:else}
            <p>Both parts are done. How was your exchange with {other?.name ?? 'them'}?</p>
            <div class="flex items-center gap-1" role="radiogroup" aria-label="Rating">
              {#each [1, 2, 3, 4, 5] as n (n)}
                <button
                  type="button"
                  class="btn-icon btn-icon-sm {n <= details.rating
                    ? 'variant-filled-warning'
                    : 'variant-ghost-surface'}"
                  onclick={() => (details.rating = n)}
                  aria-label={`${n} of 5`}
                  aria-pressed={n <= details.rating}>{n}</button
                >
              {/each}
            </div>
            <div class="space-y-2 py-2">
              <label class="flex items-center gap-2"
                ><input class="checkbox" type="checkbox" bind:checked={details.onTime} /> Delivered on
                time</label
              >
              <label class="flex items-center gap-2"
                ><input class="checkbox" type="checkbox" bind:checked={details.asAgreed} /> Matched what
                we agreed</label
              >
            </div>
            <label class="label pt-2">
              <span>{S.commentLabel}</span>
              <textarea
                class="textarea"
                rows="3"
                maxlength="200"
                bind:value={details.comment}
                placeholder="A few words about the exchange"
              ></textarea>
              <span class="text-xs text-surface-500"
                >{fill(S.commentCount, { count: details.comment.length })}</span
              >
            </label>
            <p class="text-sm text-surface-500" data-testid="review-visibility">
              {S.reviewVisibility}
            </p>
            {#if details.rating > 0 && details.rating <= 2}
              <p class="text-sm text-warning-600">
                A low rating is recorded against the exchange. Stewarding, where this opens a
                resolution, arrives in a later release.
              </p>
            {/if}
            <button
              class="variant-filled-warning btn"
              onclick={review}
              disabled={busy || !!details.reviewProblem}>Submit review</button
            >
          {/if}
        {:else if state === 'reviewed'}
          {@const done = Math.max(
            exchange.provider_done?.created_at ?? 0,
            exchange.receiver_done?.created_at ?? 0
          )}
          {@const doneOn = formatWhen(done)}
          <p data-testid="exchange-fulfilled">
            {fill(S.fulfilledReviewed, { name: other?.name ?? 'them', date: doneOn })}
          </p>
        {/if}
      </div>
    {/if}

    {#if state === 'awaitingReviews' || state === 'reviewed'}
      <div class="grid gap-4 md:grid-cols-2">
        {@render reviewCard('Your review', myReviewText)}
        {@render reviewCard(
          other?.name ? fill(S.review, { name: other.name }) : 'Their review',
          theirReviewText
        )}
      </div>
    {/if}

    <div class="space-y-1 text-sm text-surface-500">
      <p>Written up {formatWhen(exchange.created_at)}</p>
      {#if exchange.response}<p>
          {exchange.response.accepted ? 'Accepted' : 'Declined'}
          {formatWhen(exchange.response.created_at)}
        </p>{/if}
      {#if exchange.provider_done}<p>
          Provider done {formatWhen(exchange.provider_done.created_at)}
        </p>{/if}
      {#if exchange.receiver_done}<p>
          Receiver done {formatWhen(exchange.receiver_done.created_at)}
        </p>{/if}
      {#if exchange.cancellation}<p>
          {state === 'withdrawn' ? 'Withdrawn' : 'Cancelled'}
          {formatWhen(exchange.cancellation.created_at)}
        </p>{/if}
    </div>
  {/if}
</section>
