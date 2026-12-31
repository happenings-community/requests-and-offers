<script lang="ts">
  import { onMount } from 'svelte';
  import { getModalStore, getToastStore } from '@skeletonlabs/skeleton';
  import InvitationModal from '$lib/components/users/InvitationModal.svelte';
  import usersStore from '$lib/stores/users.store.svelte';
  import {
    acceptInvitation,
    useInvitationWatch
  } from '$lib/composables/domain/invitations/useMyInvitations.svelte';

  // Shows an invitation as it arrives (ruling 46), as ApprovalWatcher shows an approval.
  const modalStore = getModalStore();
  const toastStore = getToastStore();

  const watch = useInvitationWatch({
    hasProfile: () => !!usersStore.currentUser?.original_action_hash,
    onInvited: (invitation) =>
      modalStore.trigger({
        type: 'component',
        component: { ref: InvitationModal },
        meta: { invitation },
        response: async (accepted: boolean) => {
          if (!accepted) return;
          if (await acceptInvitation(invitation)) {
            window.location.reload();
          } else {
            modalStore.close();
            toastStore.trigger({
              message: 'That invitation could not be accepted. It may have been withdrawn.',
              background: 'variant-filled-error'
            });
          }
        }
      })
  });

  onMount(() => watch.start());
</script>
