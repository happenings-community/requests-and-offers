<script lang="ts">
  import { pageTitle } from '$lib/utils/page-title';
  import StatusTable from '$lib/components/shared/status/StatusTable.svelte';
  import administrationStore from '$lib/stores/administration.store.svelte';
  import { storeEventBus } from '$lib/stores/storeEvents';
  import { ConicGradient, type ConicStop } from '@skeletonlabs/skeleton';
  import { useEffectTask } from '$lib/composables/ui/useEffectTask.svelte';
  import type { AdministrationError } from '$lib/errors/administration.errors';
  import { Option } from 'effect';
  import { onMount, onDestroy } from 'svelte';
  import { paths } from '$lib/paths';

  const { allOrganizationsStatusesHistory } = $derived(administrationStore);

  // The fetch is a fiber this page owns: leaving the page interrupts it, and a refetch
  // replaces one still in flight.
  const historyTask = useEffectTask<void, AdministrationError>();

  // The spinner shows until the first fetch has an outcome, not just until it has started.
  // A refetch after a status change keeps the table on screen rather than blanking it.
  const isLoading = $derived(Option.isNone(historyTask.exit));

  let unsubscribeOrgStatus: (() => void) | null = null;

  const conicStops: ConicStop[] = [
    { color: 'transparent', start: 0, end: 0 },
    { color: 'rgb(var(--color-secondary-500))', start: 75, end: 50 }
  ];

  function loadStatusHistory() {
    historyTask.run(administrationStore.fetchAllOrganizationsStatusHistory());
  }

  onMount(() => {
    // Refetch whenever an organisation status changes, so the table does not
    // need a page refresh to show a new revision.
    unsubscribeOrgStatus = storeEventBus.on('organization:status:updated', () => {
      loadStatusHistory();
    });

    loadStatusHistory();
  });

  onDestroy(() => {
    if (unsubscribeOrgStatus) unsubscribeOrgStatus();
  });
</script>

<svelte:head>
  <title>{pageTitle('Organization status history', 'Admin')}</title>
</svelte:head>

<section class="space-y-10">
  <h1 class="h1 text-center">Organizations Status History</h1>

  <div class="flex justify-center gap-4">
    <a href={paths.adminOrganizations()} class="variant-ghost-secondary btn w-fit">
      Back to Organizations
    </a>
  </div>

  {#if isLoading}
    <div class="flex items-center justify-center gap-2">
      <ConicGradient stops={conicStops} spin />
      <p>Loading status history...</p>
    </div>
  {:else}
    <StatusTable statusHistory={allOrganizationsStatusesHistory} />
  {/if}
</section>
