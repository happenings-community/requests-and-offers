<script lang="ts">
  import { formatDateTime } from '$lib/utils/dates';
  import { statusChip } from '$lib/utils/profile';
  import type { Revision } from '$lib/types/ui';

  type Props = {
    statusHistory: Revision[];
    title?: string;
  };

  const { statusHistory, title }: Props = $props();

  // Convert from microseconds to milliseconds if needed
  const toMilliseconds = (timestamp: number) =>
    timestamp > 1e12 ? Math.floor(timestamp / 1000) : timestamp;

  // The profile's chip colours (statusChip), as the status stood when it was recorded: a
  // suspension that has ended since is still a suspension here. The label keeps the full
  // status, so the two kinds of suspension stay apart.
  function historyChip(revision: Revision): { label: string; variant: string } | null {
    const chip = statusChip(revision?.status, toMilliseconds(revision?.timestamp));
    if (!chip) return null;
    const type = revision.status.status_type;
    return { label: type.charAt(0).toUpperCase() + type.slice(1), variant: chip.variant };
  }

  function formatDurationInDays(duration: number): string {
    if (!duration) return 'N/A';
    const totalDays = duration / 1000 / 60 / 60 / 24;
    const roundedDays = Math.ceil(totalDays);
    return `${roundedDays}d`;
  }

  function formatTimestamp(timestamp: number): string {
    if (!timestamp) return 'N/A';
    return formatDateTime(toMilliseconds(timestamp));
  }
</script>

{#snippet statusLabel(revision: Revision)}
  {@const chip = historyChip(revision)}
  {#if chip}
    <span class="badge {chip.variant}" data-testid="history-status">{chip.label}</span>
  {:else}
    N/A
  {/if}
{/snippet}

<div class="flex flex-col gap-4">
  {#if title}
    <h2 class="h3 text-center font-semibold">{title}</h2>
  {/if}

  {#if statusHistory.length > 0}
    <div class="hidden overflow-x-auto md:block">
      <table class="table table-hover w-full drop-shadow-lg">
        <thead class="!bg-surface-800 dark:!bg-surface-700">
          <tr>
            <th class="whitespace-nowrap px-2">Timestamp</th>
            <th class="whitespace-nowrap px-2">Name</th>
            <th class="whitespace-nowrap px-2">Status</th>
            <th class="whitespace-nowrap px-2">Reason</th>
            <th class="whitespace-nowrap px-2">Duration</th>
          </tr>
        </thead>

        <tbody>
          {#each statusHistory as revision}
            <tr class="text-surface-900-50-token whitespace-nowrap">
              <td>{formatTimestamp(revision?.timestamp)}</td>
              <td class="whitespace-nowrap capitalize">{revision?.entity?.name || 'N/A'}</td>
              <td class="whitespace-nowrap">{@render statusLabel(revision)}</td>
              <td class="whitespace-nowrap">{revision?.status?.reason || 'N/A'}</td>
              <td class="whitespace-nowrap">
                {#if revision?.status?.duration}
                  {formatDurationInDays(revision.status.duration)}
                {:else}
                  N/A
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <!-- Card view for mobile screens -->
    <div class="grid grid-cols-1 gap-4 md:hidden">
      {#each statusHistory as revision}
        <div class="card variant-filled bg-surface-800 p-4 dark:bg-surface-700">
          <div class="flex items-center gap-4 text-white">
            <div class="min-w-0 flex-1 space-y-2">
              <h3 class="h4 truncate font-bold">
                {revision?.entity?.name || 'N/A'}
              </h3>
              <div class="">
                <p class="text-sm opacity-80">
                  {formatTimestamp(revision?.timestamp)}
                </p>
                <p class="mt-1 text-sm">{@render statusLabel(revision)}</p>
              </div>
            </div>
          </div>
          <div class="mt-4 text-white">
            <p class="text-sm opacity-80">{revision?.status?.reason || 'N/A'}</p>
          </div>
          <div class="mt-4 text-white">
            <p class="text-sm opacity-80">
              {#if revision?.status?.duration}
                {formatDurationInDays(revision.status.duration)}
              {:else}
                N/A
              {/if}
            </p>
          </div>
        </div>
      {/each}
    </div>
  {:else}
    <p class="text-center">No status history found.</p>
  {/if}
</div>
