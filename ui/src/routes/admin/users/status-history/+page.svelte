<script lang="ts">
  import { pageTitle } from '$lib/utils/page-title';
  import StatusTable from '$lib/components/shared/status/StatusTable.svelte';
  import administrationStore from '$lib/stores/administration.store.svelte';
  import { storeEventBus } from '$lib/stores/storeEvents';
  import { useEffectTask } from '$lib/composables/ui/useEffectTask.svelte';
  import type { AdministrationError } from '$lib/errors/administration.errors';
  import { ConicGradient, type ConicStop } from '@skeletonlabs/skeleton';
  import { Exit, Option } from 'effect';
  import { onMount, onDestroy } from 'svelte';

  const { allUsersStatusesHistory } = $derived(administrationStore);

  // Each fetch is a fiber this page owns: leaving the page interrupts it, and a refetch of the
  // same history replaces one still in flight.
  const usersHistoryTask = useEffectTask<void, AdministrationError>();
  const organizationsHistoryTask = useEffectTask<void, AdministrationError>();

  // As on the organizations page: the spinner until the first users fetch has an outcome, a
  // refetch keeps the table on screen, and a failed fetch says so (#654).
  const isLoading = $derived(Option.isNone(usersHistoryTask.exit));
  const failed = $derived(
    Option.isSome(usersHistoryTask.exit) &&
      Exit.isFailure(usersHistoryTask.exit.value) &&
      !Exit.isInterrupted(usersHistoryTask.exit.value)
  );

  const conicStops: ConicStop[] = [
    { color: 'transparent', start: 0, end: 0 },
    { color: 'rgb(var(--color-secondary-500))', start: 75, end: 50 }
  ];

  function loadUsersHistory() {
    usersHistoryTask.run(administrationStore.fetchAllUsersStatusHistory());
  }

  let unsubscribeUserStatus: (() => void) | null = null;
  let unsubscribeOrgStatus: (() => void) | null = null;

  // Subscribe to status update events for reactive updates
  onMount(() => {
    // Listen for user status updates
    unsubscribeUserStatus = storeEventBus.on('user:status:updated', () => {
      loadUsersHistory();
    });

    // Listen for organization status updates
    unsubscribeOrgStatus = storeEventBus.on('organization:status:updated', () => {
      organizationsHistoryTask.run(administrationStore.fetchAllOrganizationsStatusHistory());
    });

    loadUsersHistory();
  });

  // Cleanup subscriptions
  onDestroy(() => {
    if (unsubscribeUserStatus) unsubscribeUserStatus();
    if (unsubscribeOrgStatus) unsubscribeOrgStatus();
  });
</script>

<svelte:head>
  <title>{pageTitle('User status history', 'Admin')}</title>
</svelte:head>

<section class="space-y-10">
  <h1 class="h1 text-center">Status History</h1>

  {#if isLoading}
    <div class="flex items-center justify-center gap-2">
      <ConicGradient stops={conicStops} spin />
      <p>Loading status history...</p>
    </div>
  {:else if failed}
    <div class="alert variant-filled-error" data-testid="history-failed">
      <span class="text-white"
        >The status history could not be read. It may not have reached this device yet.</span
      >
      <button
        class="variant-filled btn btn-sm"
        onclick={loadUsersHistory}
        disabled={usersHistoryTask.running}
        >{usersHistoryTask.running ? 'Trying again...' : 'Try again'}</button
      >
    </div>
  {:else}
    <StatusTable statusHistory={allUsersStatusesHistory} />
  {/if}
</section>
