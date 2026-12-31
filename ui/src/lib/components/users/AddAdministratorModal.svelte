<script lang="ts">
  import ConfirmModal from '$lib/components/shared/dialogs/ConfirmModal.svelte';
  import type { ConfirmModalMeta } from '$lib/types/ui';
  import {
    Avatar,
    ConicGradient,
    getModalStore,
    getToastStore,
    type ModalComponent,
    type ModalSettings
  } from '@skeletonlabs/skeleton';
  import type { UIUser } from '$lib/types/ui';
  import administrationStore from '$lib/stores/administration.store.svelte';
  import usersStore from '$lib/stores/users.store.svelte';
  import UserName from '$lib/components/users/UserName.svelte';
  import { queueAndReverseModal } from '$lib/utils';
  import { runEffect } from '$lib/utils/effect';

  const toastStore = getToastStore();

  const { nonAdministrators } = $derived(administrationStore);
  const { currentUser } = $derived(usersStore);

  let searchInput = $state('');
  // Derived, not copied: the members can arrive after the dialog opens (F1).
  const filteredUsers: UIUser[] = $derived(
    nonAdministrators.filter(
      (user) =>
        user.name.toLowerCase().includes(searchInput.toLowerCase()) ||
        user.email.toLowerCase().includes(searchInput.toLowerCase())
    )
  );
  let isLoading = $state(false);
  const modalStore = getModalStore();

  $effect(() => {
    runEffect(administrationStore.fetchAllUsers()).catch((error) => {
      console.error('Failed to load users:', error);
    });
  });

  const conicStops: Array<{ color: string; start: number; end: number }> = [
    { color: 'transparent', start: 0, end: 0 },
    { color: 'rgb(var(--color-secondary-500))', start: 75, end: 50 }
  ];

  async function fetchUsers() {
    try {
      await runEffect(administrationStore.fetchAllUsers());
    } catch (error) {
      toastStore.trigger({
        message: 'Failed to fetch users. Please try again.',
        background: 'variant-filled-error'
      });
    } finally {
      isLoading = false;
    }
  }

  $effect(() => {
    fetchUsers();
  });

  const addAdministratorConfirmationModalMeta: ConfirmModalMeta = {
    id: 'confirm-add-administrator',
    message: 'Invite this user to be an administrator? They become one when they accept.',
    confirmLabel: 'Yes',
    cancelLabel: 'No'
  };

  const confirmModalComponent: ModalComponent = { ref: ConfirmModal };

  const confirmModal = (meta: ConfirmModalMeta, user: UIUser): ModalSettings => {
    return {
      type: 'component',
      component: confirmModalComponent,
      meta,
      async response(r: boolean) {
        if (!r) return;

        try {
          if (!currentUser?.original_action_hash || !user.original_action_hash) return;

          // An invitation names the user, not their keys: they accept it from
          // whichever of their devices they choose.
          await runEffect(
            administrationStore.addNetworkAdministrator(user.original_action_hash)
          );
          await runEffect(administrationStore.fetchAllUsers());

          toastStore.trigger({
            message: 'Invitation sent: they become an administrator when they accept it',
            background: 'variant-filled-success'
          });
          modalStore.close();
        } catch (error) {
          toastStore.trigger({
            message: 'Failed to send the invitation. Please try again.',
            background: 'variant-filled-error'
          });
          modalStore.clear();
        }
      }
    };
  };
</script>

<article class="hcron-modal p-4">
  <header class="mb-4">
    <h3 class="h3">Invite an administrator</h3>
    <div class="input-group input-group-divider mt-4 grid-cols-[auto_1fr_auto]">
      <div class="input-group-shim">🔍</div>
      <input type="search" placeholder="Search users..." bind:value={searchInput} />
    </div>
  </header>

  {#if isLoading}
    <div class="flex justify-center p-4">
      <ConicGradient stops={conicStops} spin />
    </div>
  {:else if filteredUsers.length === 0}
    <p class="text-center text-surface-400">No users found</p>
  {:else}
    <section class="space-y-4">
      {#each filteredUsers as user (user.original_action_hash)}
        <button
          type="button"
          class="card w-full cursor-pointer !bg-surface-700 p-4 text-left hover:!bg-surface-600"
          onclick={() =>
            queueAndReverseModal(
              confirmModal(addAdministratorConfirmationModalMeta, user),
              modalStore
            )}
        >
          <div class="flex items-center gap-4">
            <Avatar
              src={user?.picture
                ? URL.createObjectURL(new Blob([new Uint8Array(user.picture)]))
                : '/default_avatar.webp'}
              width="w-12"
            />
            <div class="flex-1">
              <h4 class="font-bold"><UserName {user} /></h4>
              <p class="text-sm text-surface-400">{user.email}</p>
            </div>
          </div>
        </button>
      {/each}
    </section>
  {/if}
</article>
