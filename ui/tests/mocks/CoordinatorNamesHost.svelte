<script lang="ts">
  import { untrack } from 'svelte';
  import type { UIOrganization } from '$lib/types/ui';
  import { useCoordinatorNames } from '$lib/composables/domain/organizations/useCoordinatorNames.svelte';

  /** Hands the test the composable for the organizations it is given, as a page would hold it. */
  let {
    organizations,
    onNames
  }: {
    organizations: UIOrganization[];
    onNames: (n: ReturnType<typeof useCoordinatorNames>) => void;
  } = $props();

  const names = useCoordinatorNames(() => organizations);
  // The host hands the composable out once, at mount.
  untrack(() => onNames)(names);
</script>

{#each organizations as organization (organization.name)}
  <p data-testid="names">{names.of(organization).join(', ')}</p>
{/each}
