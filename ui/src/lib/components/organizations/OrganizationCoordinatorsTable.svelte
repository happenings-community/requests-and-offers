<script lang="ts">
  import NotCountingBadge from '$lib/components/shared/status/NotCountingBadge.svelte';
  import { Avatar, getModalStore, getToastStore } from '@skeletonlabs/skeleton';
  import type { ModalComponent } from '@skeletonlabs/skeleton';
  import ConfirmModal from '$lib/components/shared/dialogs/ConfirmModal.svelte';
  import { escapeHtml } from '$lib/utils/safe-html';
  import { goto } from '$app/navigation';
  import { encodeHashToBase64 } from '@holochain/client';
  import type { ConfirmModalMeta, UIOrganization, UIUser } from '$lib/types/ui';
  import organizationsStore from '$lib/stores/organizations.store.svelte';
  import usersStore from '$lib/stores/users.store.svelte';
  import administrationStore from '$lib/stores/administration.store.svelte';
  import { getUserPictureUrl } from '$lib/utils';
  import { Effect as E } from 'effect';
  import { runEffect } from '$lib/utils/effect';
  import { paths } from '$lib/paths';

  type Props = {
    title?: string;
    organization: UIOrganization;
    searchQuery?: string;
    sortBy?: 'name' | 'status';
    sortOrder?: 'asc' | 'desc';
  };

  const {
    title,
    organization,
    searchQuery = '',
    sortBy = 'name',
    sortOrder = 'asc'
  }: Props = $props();

  let agentIsCoordinator = $state(false);
  let coordinators = $state<UIUser[]>([]);
  let loading = $state(false);
  let error = $state<string | null>(null);

  const modalStore = getModalStore();
  const confirmModalComponent: ModalComponent = { ref: ConfirmModal };
  const toastStore = getToastStore();

  $effect(() => {
    loadCoordinators();
  });

  async function loadCoordinators() {
    if (!organization.original_action_hash) return;

    try {
      loading = true;
      error = null;
      const coordinatorLinks = organization.coordinators;
      coordinators = await runEffect(usersStore.getUsersByActionHashes(coordinatorLinks));

      // Only check coordinator status if we have a current user
      if (usersStore.currentUser?.original_action_hash) {
        agentIsCoordinator = await runEffect(
          organizationsStore.isOrganizationCoordinator(
            organization.original_action_hash,
            usersStore.currentUser.original_action_hash
          )
        );
      } else {
        agentIsCoordinator = false;
      }
    } catch (e) {
      error = e instanceof Error ? e.message : 'Failed to load coordinators';
      console.error('Failed to load coordinators:', e);
    } finally {
      loading = false;
    }
  }

  // Sort and filter coordinators
  function getSortedAndFilteredCoordinators() {
    if (coordinators.length === 0) return [];

    // First, sort the coordinators
    const sorted = [...coordinators].sort((a, b) => {
      if (sortBy === 'name') {
        return sortOrder === 'asc' ? a.name.localeCompare(b.name) : b.name.localeCompare(a.name);
      } else {
        // Sort by status
        const statusA = a.status?.status_type || '';
        const statusB = b.status?.status_type || '';
        return sortOrder === 'asc'
          ? statusA.localeCompare(statusB)
          : statusB.localeCompare(statusA);
      }
    });

    // Then filter by search query
    if (!searchQuery) return sorted;

    return sorted.filter((coordinator) =>
      coordinator.name.toLowerCase().includes(searchQuery.toLowerCase())
    );
  }

  const displayCoordinators = $derived(getSortedAndFilteredCoordinators());

  // Coordinators remove each other, but not the last one. Administrators may remove
  // the last one too: they look after the organisation until a new coordinator accepts
  // an invitation, or suspend it. Stewards may as well in the zome; this interface
  // offers it to them once it knows who stewards are (a later stewarding step).
  const asAdministrator = $derived(administrationStore.agentIsAdministrator);
  const canRemove = $derived(agentIsCoordinator || asAdministrator);
  const isLast = $derived(coordinators.length <= 1);
  const removeBlocked = $derived(isLast && !asAdministrator);

  async function handleRemoveCoordinator(coordinator: UIUser) {
    if (!coordinator.original_action_hash || !organization.original_action_hash) return;

    try {
      // Confirm removal
      const confirmed = await new Promise<boolean>((resolve) => {
        modalStore.trigger({
          type: 'component',
          component: confirmModalComponent,
          meta: {
            id: 'remove-coordinator',
            message: isLast
              ? `${escapeHtml(coordinator.name)} is this organisation's last coordinator. Once removed, it will have none: administrators and stewards look after it until a new coordinator accepts an invitation, or it can be suspended. Remove them?`
              : `Are you sure you want to remove ${escapeHtml(coordinator.name)} as a coordinator? They can be invited back.`,
            confirmLabel: 'Remove',
            cancelLabel: 'Cancel'
          } as ConfirmModalMeta,
          response: (r: boolean) => resolve(r)
        });
      });

      if (!confirmed) return;

      loading = true;
      await runEffect(
        organizationsStore.removeCoordinator(
          organization.original_action_hash!,
          coordinator.original_action_hash
        )
      );

      toastStore.trigger({
        message: 'Coordinator removed successfully',
        background: 'variant-filled-success'
      });

      await loadCoordinators();
    } catch (e) {
      console.error('Error removing coordinator:', e);
      toastStore.trigger({
        message: 'Failed to remove coordinator',
        background: 'variant-filled-error'
      });
    } finally {
      loading = false;
    }
  }

  function isContact(coordinator: UIUser): boolean {
    if (!organization.contact?.user_hash || !coordinator.original_action_hash) return false;
    return (
      encodeHashToBase64(coordinator.original_action_hash) ===
      encodeHashToBase64(organization.contact.user_hash)
    );
  }

  // Navigate to user profile
  function navigateToUserProfile(user: UIUser) {
    if (user.original_action_hash) {
      goto(paths.userProfile(user.original_action_hash));
    }
  }
</script>

<div class="card space-y-4 p-4">
  <header class="card-header">
    <h3 class="h3">{title || 'Organization Coordinators'}</h3>
  </header>

  {#if loading}
    <div class="flex items-center justify-center p-4">
      <span class="loading loading-spinner loading-lg"></span>
    </div>
  {:else if error}
    <div class="alert variant-filled-error" role="alert">
      {error}
    </div>
  {:else if coordinators.length === 0}
    <div class="alert variant-ghost-surface" role="alert">No coordinators found.</div>
  {:else}
    <div class="hidden overflow-x-auto md:block">
      <table class="table table-hover w-full">
        <thead>
          <tr>
            <th class="whitespace-nowrap">Name</th>
            <th class="whitespace-nowrap">Type</th>
            <th class="whitespace-nowrap">Actions</th>
          </tr>
        </thead>
        <tbody>
          {#each displayCoordinators as coordinator (coordinator.original_action_hash)}
            <tr>
              <td class="flex gap-2 whitespace-nowrap">
                <button
                  class="flex items-center gap-2 hover:text-primary-500 dark:hover:text-primary-400"
                  onclick={() => navigateToUserProfile(coordinator)}
                >
                  <Avatar src={getUserPictureUrl(coordinator)} width="w-12" />
                  <span class="ml-2">{coordinator.name}</span>
                  {#if isContact(coordinator)}
                    <span class="variant-soft-primary badge ml-2">Contact</span>
                  {/if}
                  <NotCountingBadge status={coordinator.status} />
                </button>
              </td>
              <td class="whitespace-nowrap">
                <span>
                  {coordinator.user_type.charAt(0).toUpperCase() + coordinator.user_type.slice(1)}
                </span>
              </td>
              <td class="whitespace-nowrap">
                <div class="flex gap-2">
                  {#if canRemove}
                    <button
                      class="variant-filled-error btn btn-sm"
                      onclick={() => handleRemoveCoordinator(coordinator)}
                      disabled={loading || removeBlocked}
                      title={removeBlocked ? 'Cannot remove last coordinator' : ''}
                      aria-label={`Remove ${coordinator.name} as coordinator`}
                    >
                      Remove
                    </button>
                  {/if}
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <!-- Card view for mobile screens -->
    <div class="grid grid-cols-1 gap-4 md:hidden">
      {#each displayCoordinators as coordinator (coordinator.original_action_hash)}
        <div class="card variant-filled p-4">
          <button
            class="flex w-full items-center gap-4"
            onclick={() => navigateToUserProfile(coordinator)}
          >
            <Avatar src={getUserPictureUrl(coordinator)} width="w-16" />
            <div class="min-w-0 flex-1">
              <h3 class="h4 truncate font-bold">
                {coordinator.name}
                {#if isContact(coordinator)}
                  <span class="variant-soft-primary badge ml-1">Contact</span>
                {/if}
                <NotCountingBadge status={coordinator.status} />
              </h3>
              <p class="text-sm opacity-80">
                {coordinator.user_type.charAt(0).toUpperCase() + coordinator.user_type.slice(1)}
              </p>
            </div>
          </button>
          {#if canRemove}
            <div class="mt-4">
              <button
                class="variant-filled-error btn w-full"
                onclick={() => handleRemoveCoordinator(coordinator)}
                disabled={loading || removeBlocked}
                title={removeBlocked ? 'Cannot remove last coordinator' : ''}
                aria-label={`Remove ${coordinator.name} as coordinator`}
              >
                Remove Coordinator
              </button>
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>
