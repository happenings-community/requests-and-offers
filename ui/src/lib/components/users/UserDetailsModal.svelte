<script lang="ts">
  import { formatDateTime } from '$lib/utils/dates';
  import { suspensionEndDate } from '$lib/utils/suspension';
  import { page } from '$app/state';
  import { Avatar, getModalStore } from '@skeletonlabs/skeleton';
  import { onMount } from 'svelte';
  import ActionBar from '$lib/components/shared/ActionBar.svelte';
  import type { UIUser, UIStatus } from '$lib/types/ui';
  import UserName from '$lib/components/users/UserName.svelte';
  import administrationStore from '$lib/stores/administration.store.svelte';
  import { AdministrationEntity } from '$lib/types/holochain';
  import { Effect as E } from 'effect';
  import { encodeHashToBase64 } from '@holochain/client';
  import { useEffectTask } from '$lib/composables/ui/useEffectTask.svelte';
  import { storeEventBus } from '$lib/stores/storeEvents';
  import MarkdownRenderer from '$lib/components/shared/MarkdownRenderer.svelte';
  import { paths } from '$lib/paths';

  type Props = {
    user: UIUser;
  };

  const modalStore = getModalStore();
  const { user }: Props = $modalStore[0].meta;

  let suspensionDate = $state('');
  let userStatus: UIStatus | null = $state(null);

  let userPictureUrl: string = $derived(
    user?.picture
      ? URL.createObjectURL(new Blob([new Uint8Array(user.picture)]))
      : '/default_avatar.webp'
  );

  // The fetch is a fiber this modal owns: closing the modal interrupts it, so a late status can
  // never be written into a modal that is gone (#134), and a refresh replaces one in flight.
  const statusTask = useEffectTask<void, never>();

  function fetchUserStatus() {
    statusTask.run(
      administrationStore
        .getLatestStatusForEntity(user.original_action_hash!, AdministrationEntity.Users)
        .pipe(
          E.tap((status) =>
            E.sync(() => {
              userStatus = status;

              console.log('Debug UserDetailsModal - User status:', userStatus);

              const ends = suspensionEndDate(userStatus?.suspended_until);
              if (ends) suspensionDate = formatDateTime(ends);
            })
          ),
          E.asVoid,
          E.catchAll((error) =>
            E.sync(() => console.log('Debug UserDetailsModal - Error fetching status:', error))
          )
        )
    );
  }

  onMount(() => {
    // Initial status fetch
    fetchUserStatus();

    // Listen for status updates
    const unsubscribe = storeEventBus.on('user:status:updated', (event) => {
      console.log('Debug UserDetailsModal - Status update event received:', event);
      const updatedUser = event.user;

      // Check if this event is for the current user
      // Hashes are Uint8Arrays: `===` is true only for the same object, so compare the bytes.
      if (
        updatedUser.original_action_hash &&
        user.original_action_hash &&
        encodeHashToBase64(updatedUser.original_action_hash) ===
          encodeHashToBase64(user.original_action_hash)
      ) {
        console.log('Debug UserDetailsModal - Refreshing status for current user');
        fetchUserStatus();
      }
    });

    // Cleanup event listener
    return () => {
      unsubscribe();
    };
  });
</script>

<article class="hcron-modal">
  {#if user}
    <!-- Header Section -->
    <div class="mb-6 flex flex-col items-center gap-6">
      <div onload={() => URL.revokeObjectURL(userPictureUrl)}>
        <Avatar src={userPictureUrl} width="w-32" background="bg-surface-100-800-token" />
      </div>
      <div class="flex min-w-0 flex-col items-center">
        <h2 class="h2 mb-1 truncate font-bold"><UserName {user} /></h2>
        <p class="text-surface-300">Nickname/Handle: {user.nickname}</p>
        {#if user.bio}
          <MarkdownRenderer content={user.bio || ''} class="mt-3 text-center leading-relaxed" />
        {/if}
      </div>
    </div>

    <!-- Status Section (Admin Only) -->
    {#if page.url.pathname.startsWith(paths.admin())}
      <div class=" mb-6 p-4">
        <h3 class="h4 mb-3 font-semibold">Status Information</h3>
        <div class="space-y-3">
          <div class="flex items-center">
            <span class="min-w-[120px] font-medium">Status:</span>
            <span
              class="chip"
              class:variant-ghost-primary={userStatus?.status_type === 'pending'}
              class:variant-ghost-error={userStatus?.status_type === 'rejected' ||
                userStatus?.status_type === 'suspended indefinitely'}
              class:variant-ghost-success={userStatus?.status_type === 'accepted'}
              class:variant-ghost-warning={userStatus?.status_type === 'suspended temporarily'}
            >
              {userStatus?.status_type || 'Active'}
            </span>
          </div>
          {#if suspensionDate}
            <div class="flex items-center">
              <span class="min-w-[120px] font-medium">Suspended until:</span>
              <span class="text-error-500">{suspensionDate}</span>
            </div>
          {/if}
          {#if userStatus?.reason}
            <!-- A pending reason is an earlier request for more information (#331) -->
            <div class="flex items-start">
              <span class="min-w-[120px] font-medium">
                {userStatus.status_type === 'pending' ? 'Information requested:' : 'Reason:'}
              </span>
              <span class="text-surface-700-200-token">{userStatus.reason}</span>
            </div>
          {/if}
        </div>
      </div>
    {/if}

    <!-- Basic Information -->
    <div class="space-y-6">
      <div class=" rounded-lg border-2 border-slate-400 p-4">
        <h3 class="h4 mb-3 font-semibold">Basic Information</h3>
        <div class="space-y-3">
          <div class="flex items-center">
            <span class="min-w-[120px] font-medium">Type:</span>
            <span class="variant-ghost-secondary chip">{user.user_type}</span>
          </div>
          <div class="flex items-center">
            <span class=" min-w-[120px] font-medium">Email:</span>
            <span class="cursor-pointer text-tertiary-500 hover:text-tertiary-600 hover:underline"
              >{user.email}</span
            >
          </div>
          {#if user.phone}
            <div class="flex items-center">
              <span class="min-w-[120px] font-medium">Phone:</span>
              <span>{user.phone}</span>
            </div>
          {/if}
        </div>
      </div>

      <!-- Additional Information -->
      {#if user.time_zone || user.location}
        <div class=" rounded-lg border-2 border-slate-400 p-4">
          <h3 class="h4 mb-3 font-semibold">Additional Information</h3>
          <div class="space-y-3">
            {#if user.time_zone}
              <div class="flex items-center">
                <span class="min-w-[120px] font-medium">Timezone:</span>
                <span>{user.time_zone}</span>
              </div>
            {/if}
            {#if user.location}
              <div class="flex items-center">
                <span class="min-w-[120px] font-medium">Location:</span>
                <span>{user.location}</span>
              </div>
            {/if}
          </div>
        </div>
      {/if}
    </div>

    <!-- Admin actions and the decision come after the whole application, so it
         is read before it is decided (#331). -->
    {#if page.url.pathname.startsWith('/admin')}
      <div class="mt-6 border-t border-surface-500 pt-6">
        <ActionBar entity={user} />
      </div>
    {/if}
  {/if}

  <!-- Footer -->
  <div class="mt-6 flex justify-end">
    <button
      class="variant-filled-surface btn"
      onclick={() => {
        // Let the opener refresh, as backdrop and Escape already do.
        $modalStore[0]?.response?.(false);
        modalStore.close();
      }}
    >
      Close
    </button>
  </div>
</article>
