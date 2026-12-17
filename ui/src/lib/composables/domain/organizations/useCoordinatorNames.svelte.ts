import { untrack } from 'svelte';
import { encodeHashToBase64 } from '@holochain/client';
import usersStore from '$lib/stores/users.store.svelte';
import { formatUserName } from '$lib/schemas/users.schemas';
import { runEffect } from '$lib/utils/effect';
import type { UIOrganization } from '$lib/types/ui';

/**
 * The names of the coordinators of the organizations in a list, so the list can say who
 * coordinates each one (Anita's design review, December 2026).
 *
 * Each coordinator is read once, by `getUserByActionHash`, which the users store caches; a
 * coordinator already asked for is never asked for again, so a list read twice costs nothing
 * more. A coordinator whose profile cannot be read is left out rather than shown as unknown.
 *
 * Call it during component initialisation, like any rune-based composable.
 */
export function useCoordinatorNames(organizations: () => UIOrganization[]) {
  const names = $state<Record<string, string>>({});
  const asked = new Set<string>();

  $effect(() => {
    const coordinators = organizations().flatMap((organization) => organization.coordinators ?? []);
    untrack(() => {
      for (const hash of coordinators) {
        const key = encodeHashToBase64(hash);
        if (asked.has(key)) continue;
        asked.add(key);
        runEffect(usersStore.getUserByActionHash(hash))
          .then((user) => {
            if (user?.name) names[key] = formatUserName(user.name);
          })
          .catch((error) => console.error('Failed to read an organization coordinator:', error));
      }
    });
  });

  return {
    /** The names read so far of this organization's coordinators, in its own order. */
    of(organization: UIOrganization): string[] {
      return (organization.coordinators ?? [])
        .map((hash) => names[encodeHashToBase64(hash)])
        .filter((name): name is string => Boolean(name));
    }
  };
}
