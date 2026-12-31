<script lang="ts">
  import { suspendedNow } from '$lib/utils/suspension';

  // Decision 3 of stewarding step 4's read side: a suspended person's roles stay on
  // record, marked, so others see who holds them and that they do not count for now.
  type Props = {
    status?: { status_type: string; suspended_until?: number | null };
  };

  const { status }: Props = $props();
</script>

{#if suspendedNow(status)}
  <span
    class="variant-soft-warning badge ml-2"
    title="Their profile is suspended, so this role does not count until they are reinstated"
  >
    Not counting while suspended
  </span>
{/if}
