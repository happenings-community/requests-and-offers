<script lang="ts">
  /** Invitations for the current user, with Accept (ruling 46). */
  import { getToastStore } from '@skeletonlabs/skeleton';
  import {
    useMyInvitations,
    describeInvitation
  } from '$lib/composables/domain/invitations/useMyInvitations.svelte';

  const toastStore = getToastStore();
  const mine = useMyInvitations();

  async function accept(view: (typeof mine.invitations)[number]) {
    const accepted = await mine.accept(view);
    toastStore.trigger(
      accepted
        ? { message: 'Invitation accepted', background: 'variant-filled-success' }
        : {
            message:
              'That invitation could not be accepted. It may have been withdrawn, or already taken up.',
            background: 'variant-filled-error'
          }
    );
  }

  $effect(() => {
    mine.load();
  });
</script>

{#if !mine.loading && mine.invitations.length > 0}
  <section class="card w-full max-w-2xl space-y-3 p-4" data-testid="my-invitations">
    <h2 class="h3">Invitations for you</h2>
    <ul class="space-y-2">
      {#each mine.invitations as view (view.hash.toString())}
        <li class="flex items-center justify-between gap-4">
          <span>{describeInvitation(view)}</span>
          <button
            class="variant-filled-primary btn btn-sm"
            disabled={mine.accepting !== null}
            onclick={() => accept(view)}
          >
            {mine.accepting === view.hash.toString() ? 'Accepting…' : 'Accept'}
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/if}
