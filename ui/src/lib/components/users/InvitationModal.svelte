<script lang="ts">
  import { getModalStore } from '@skeletonlabs/skeleton';
  import { describeInvitation } from '$lib/composables/domain/invitations/useMyInvitations.svelte';
  import type { InvitationView } from '$lib/services/zomes/administration.service';

  // Shown when someone who could give a role or a membership invites the member
  // (ruling 46), in the same form as the approval. Accepting writes the member's own
  // grant or membership, then the app reloads to bring everything up to date.
  const modalStore = getModalStore();
  const view = $modalStore[0]?.meta?.invitation as InvitationView;
  let accepting = $state(false);

  function accept() {
    accepting = true;
    $modalStore[0]?.response?.(true);
  }

  function later() {
    $modalStore[0]?.response?.(false);
    modalStore.close();
  }
</script>

<article class="hcron-modal z-50 !bg-surface-800" data-testid="invitation-modal">
  <div class="flex flex-col items-center gap-6 text-center">
    <h2 class="h3">You have been invited</h2>
    <p>{describeInvitation(view)}.</p>
    <p class="text-sm">
      Nothing changes unless you accept. If you accept, the app will reload to bring everything up
      to date. You can also accept later from your profile.
    </p>
    <div class="flex flex-wrap justify-center gap-4">
      <button class="variant-filled-primary btn" disabled={accepting} onclick={accept}>
        {accepting ? 'Accepting…' : 'Accept'}
      </button>
      <button class="variant-filled-surface btn" disabled={accepting} onclick={later}
        >Not now</button
      >
    </div>
  </div>
</article>
