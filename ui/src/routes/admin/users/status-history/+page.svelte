<script lang="ts">
  import { pageTitle } from '$lib/utils/page-title';
  import StatusTable from '$lib/components/shared/status/StatusTable.svelte';
  import administrationStore from '$lib/stores/administration.store.svelte';
  import { storeEventBus } from '$lib/stores/storeEvents';
  import { useEffectTask } from '$lib/composables/ui/useEffectTask.svelte';
  import type { AdministrationError } from '$lib/errors/administration.errors';
  import { onMount, onDestroy } from 'svelte';

  const { allUsersStatusesHistory } = $derived(administrationStore);

  // Each fetch is a fiber this page owns: leaving the page interrupts it, and a refetch of the
  // same history replaces one still in flight.
  const usersHistoryTask = useEffectTask<void, AdministrationError>();
  const organizationsHistoryTask = useEffectTask<void, AdministrationError>();

  let unsubscribeUserStatus: (() => void) | null = null;
  let unsubscribeOrgStatus: (() => void) | null = null;

  // Subscribe to status update events for reactive updates
  onMount(() => {
    // Listen for user status updates
    unsubscribeUserStatus = storeEventBus.on('user:status:updated', () => {
      usersHistoryTask.run(administrationStore.fetchAllUsersStatusHistory());
    });

    // Listen for organization status updates
    unsubscribeOrgStatus = storeEventBus.on('organization:status:updated', () => {
      organizationsHistoryTask.run(administrationStore.fetchAllOrganizationsStatusHistory());
    });

    usersHistoryTask.run(administrationStore.fetchAllUsersStatusHistory());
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

  <StatusTable statusHistory={allUsersStatusesHistory} />
</section>
