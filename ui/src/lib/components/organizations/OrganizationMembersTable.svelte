<script lang="ts">
  import { Avatar, getModalStore, getToastStore } from '@skeletonlabs/skeleton';
  import type { ModalComponent } from '@skeletonlabs/skeleton';
  import ConfirmModal from '$lib/components/shared/dialogs/ConfirmModal.svelte';
  import { escapeHtml } from '$lib/utils/safe-html';
  import type { ConfirmModalMeta, UIOrganization, UIUser } from '$lib/types/ui';
  import organizationsStore from '$lib/stores/organizations.store.svelte';
  import usersStore from '$lib/stores/users.store.svelte';
  import { getUserPictureUrl } from '$lib/utils';
  import { Effect as E } from 'effect';
  import { runEffect } from '$lib/utils/effect';
  import { paths } from '$lib/paths';

  type Props = {
    title?: string;
    organization: UIOrganization;
    searchQuery?: string;
    sortBy?: 'name' | 'role' | 'status';
    sortOrder?: 'asc' | 'desc';
    memberOnly?: boolean;
    /** Fetches the organisation again after a removal, so `organization` is current.
     *  Resolves true when it handed down a fresh copy. Must not throw: it reports its own
     *  failure, after a removal that did succeed. */
    onChanged?: () => Promise<boolean>;
  };

  const {
    title,
    organization,
    searchQuery = '',
    sortBy = 'name',
    sortOrder = 'asc',
    memberOnly = false,
    onChanged
  }: Props = $props();

  let agentIsCoordinator = $state(false);
  let members = $state<UIUser[]>([]);
  let loading = $state(false);
  let error = $state<string | null>(null);

  const modalStore = getModalStore();
  const confirmModalComponent: ModalComponent = { ref: ConfirmModal };
  const toastStore = getToastStore();

  $effect(() => {
    loadMembers();
  });

  async function loadMembers() {
    if (!organization.original_action_hash) return;

    try {
      loading = true;
      error = null;
      const memberLinks = organization.members;

      members = await runEffect(usersStore.getUsersByActionHashes(memberLinks));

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
      error = e instanceof Error ? e.message : 'Failed to load members';
      console.error('Failed to load members:', e);
    } finally {
      loading = false;
    }
  }

  // Sort and filter members
  function getSortedAndFilteredMembers() {
    if (members.length === 0) return [];

    // First, sort the members
    let sorted = [...members].sort((a, b) => {
      if (sortBy === 'name') {
        return sortOrder === 'asc' ? a.name.localeCompare(b.name) : b.name.localeCompare(a.name);
      } else if (sortBy === 'role') {
        const aIsCoordinator = organization.coordinators.some((coordinatorHash) =>
          compareUint8Arrays(coordinatorHash, a.original_action_hash!)
        );
        const bIsCoordinator = organization.coordinators.some((coordinatorHash) =>
          compareUint8Arrays(coordinatorHash, b.original_action_hash!)
        );
        return sortOrder === 'asc'
          ? aIsCoordinator === bIsCoordinator
            ? 0
            : aIsCoordinator
              ? 1
              : -1
          : aIsCoordinator === bIsCoordinator
            ? 0
            : aIsCoordinator
              ? -1
              : 1;
      } else {
        // Sort by status
        const statusA = a.status?.status_type || '';
        const statusB = b.status?.status_type || '';
        return sortOrder === 'asc'
          ? statusA.localeCompare(statusB)
          : statusB.localeCompare(statusA);
      }
    });

    // Then filter by search query and member-only
    if (memberOnly) {
      sorted = sorted.filter(
        (member) =>
          !organization.coordinators.some((coordinatorHash) =>
            compareUint8Arrays(coordinatorHash, member.original_action_hash!)
          )
      );
    }

    if (!searchQuery) return sorted;

    return sorted.filter((member) => member.name.toLowerCase().includes(searchQuery.toLowerCase()));
  }

  function compareUint8Arrays(a: Uint8Array, b: Uint8Array): boolean {
    if (a.length !== b.length) return false;
    return a.every((val, i) => val === b[i]);
  }

  const displayMembers = $derived(getSortedAndFilteredMembers());

  async function handleRemoveMember(member: UIUser) {
    // True once the page has handed down the organisation as it now is.
    let refreshed = false;
    if (!member.original_action_hash || !organization.original_action_hash) return;

    try {
      // Confirm removal
      const confirmed = await new Promise<boolean>((resolve) => {
        modalStore.trigger({
          type: 'component',
          component: confirmModalComponent,
          meta: {
            id: 'remove-member',
            message: `Are you sure you want to remove ${escapeHtml(member.name)} from the organization? This action cannot be undone.`,
            confirmLabel: 'Remove',
            cancelLabel: 'Cancel'
          } as ConfirmModalMeta,
          response: (r: boolean) => resolve(r)
        });
      });

      if (!confirmed) return;

      loading = true;
      await runEffect(
        organizationsStore.removeMember(
          organization.original_action_hash,
          member.original_action_hash
        )
      );

      toastStore.trigger({
        message: 'Member removed successfully',
        background: 'variant-filled-success'
      } as any);

      // The page fetches the organisation again and hands it down; the effect above then
      // reloads the list from it, once, and ends the spinner. Without a fresh copy (no page,
      // or its fetch failed), reload here from the copy this table has.
      refreshed = (await onChanged?.()) ?? false;
      if (!refreshed) await loadMembers();
    } catch (e) {
      console.error('Error removing member:', e);
      toastStore.trigger({
        message: 'Failed to remove member',
        background: 'variant-filled-error'
      } as any);
    } finally {
      // After a refresh the effect's reload ends the spinner, once the new list is drawn.
      if (!refreshed) loading = false;
    }
  }

  $effect(() => {
    isCoordinator();
  });

  async function isCoordinator() {
    if (!organization?.original_action_hash || !usersStore.currentUser?.original_action_hash)
      return;
    agentIsCoordinator = await runEffect(
      organizationsStore.isOrganizationCoordinator(
        organization.original_action_hash,
        usersStore.currentUser.original_action_hash
      )
    );
  }
</script>

<div class="card space-y-4 p-4">
  <header class="card-header">
    <h3 class="h3">{title || 'Organization Members'}</h3>
  </header>

  {#if loading}
    <div class="flex items-center justify-center p-4">
      <span class="loading loading-spinner loading-lg"></span>
    </div>
  {:else if error}
    <div class="alert variant-filled-error" role="alert">
      {error}
    </div>
  {:else if members.length === 0}
    <div class="alert variant-ghost-surface" role="alert">No members found.</div>
  {:else}
    <!-- Table view for larger screens -->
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
          {#each displayMembers as member (member.original_action_hash)}
            <tr>
              <td class="flex items-center gap-2 whitespace-nowrap">
                <a href={paths.userProfile(member.original_action_hash!)}>
                  <Avatar src={getUserPictureUrl(member)} width="w-12" />
                  {member.name}
                </a>
              </td>
              <td class="whitespace-nowrap">
                <span>
                  {member.user_type.charAt(0).toUpperCase() + member.user_type.slice(1)}
                </span>
              </td>
              <td class="whitespace-nowrap">
                {#if agentIsCoordinator}
                  <button
                    class="variant-filled-error btn btn-sm"
                    onclick={() => handleRemoveMember(member)}
                    disabled={loading}
                    aria-label={`Remove ${member.name} from organization`}
                  >
                    Remove
                  </button>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <!-- Card view for mobile screens -->
    <div class="grid grid-cols-1 gap-4 md:hidden">
      {#each displayMembers as member (member.original_action_hash)}
        <div class="card variant-filled p-4">
          <div class="flex items-center gap-4">
            <Avatar src={getUserPictureUrl(member)} width="w-16" />
            <div class="min-w-0 flex-1">
              <h3 class="h4 truncate font-bold">{member.name}</h3>
              <p class="text-sm opacity-80">
                {member.user_type.charAt(0).toUpperCase() + member.user_type.slice(1)}
              </p>
            </div>
          </div>
          {#if agentIsCoordinator}
            <div class="mt-4">
              <button
                class="variant-filled-error btn w-full"
                onclick={() => handleRemoveMember(member)}
                disabled={loading}
                aria-label={`Remove ${member.name} from organization`}
              >
                Remove Member
              </button>
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>
