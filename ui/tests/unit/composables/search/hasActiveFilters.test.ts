import { describe, expect, it } from 'vitest';
import { useOfferSearch } from '$lib/composables/search/useOfferSearch.svelte';
import { useOrganizationSearch } from '$lib/composables/search/useOrganizationSearch.svelte';
import { useRequestSearch } from '$lib/composables/search/useRequestSearch.svelte';
import { useServiceTypeSearch } from '$lib/composables/search/useServiceTypeSearch.svelte';
import { useUserSearch } from '$lib/composables/search/useUserSearch.svelte';

/** The « Clear » button of each list shows only while `hasActiveFilters` is true. */
describe.each([
  ['offers', useOfferSearch],
  ['organisations', useOrganizationSearch],
  ['requests', useRequestSearch],
  ['service types', useServiceTypeSearch],
  ['users', useUserSearch]
])('the %s search', (_name, useSearch) => {
  it('reports an active filter once something is typed, and none after clearing', () => {
    const search = useSearch();
    expect(search.hasActiveFilters).toBe(false);

    search.updateSearchTerm('garden');
    expect(search.hasActiveFilters, 'the Clear button would stay hidden').toBe(true);

    search.clearAllFilters();
    expect(search.hasActiveFilters).toBe(false);
  });
});
