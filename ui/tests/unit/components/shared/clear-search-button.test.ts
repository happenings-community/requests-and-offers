import { describe, expect, it } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import OfferFilterControls from '$lib/components/offers/OfferFilterControls.svelte';
import OrganizationFilterControls from '$lib/components/organizations/OrganizationFilterControls.svelte';
import RequestFilterControls from '$lib/components/requests/RequestFilterControls.svelte';
import ServiceTypeSearch from '$lib/components/service-types/ServiceTypeSearch.svelte';
import UserFilterControls from '$lib/components/users/UserFilterControls.svelte';

const clearButton = () => screen.queryByRole('button', { name: /^Clear (Search|All)$/ });

/** The button was in the markup of the five list searches and never appeared. */
describe.each([
  ['offers', () => render(OfferFilterControls, { offers: [] })],
  ['organizations', () => render(OrganizationFilterControls, { organizations: [] })],
  ['requests', () => render(RequestFilterControls, { requests: [] })],
  ['service types', () => render(ServiceTypeSearch, { serviceTypes: [] })],
  ['users', () => render(UserFilterControls, { users: [] })]
])('the Clear button of the %s search', (_name, renderSearch) => {
  it('appears once something is typed, empties the field, and goes', async () => {
    renderSearch();
    const field = screen.getByRole<HTMLInputElement>('searchbox');
    expect(clearButton()).toBeNull();

    await fireEvent.input(field, { target: { value: 'garden' } });
    const button = clearButton();
    expect(button, 'no Clear button while a search is active').not.toBeNull();

    await fireEvent.click(button!);
    expect(field.value).toBe('');
    expect(clearButton()).toBeNull();
  });
});

describe.each([
  ['service types', () => render(ServiceTypeSearch, { serviceTypes: [] }), 'technical'],
  ['users', () => render(UserFilterControls, { users: [] }), 'creator']
])('the Clear button of the %s search, with only the menu set', (_name, renderSearch, choice) => {
  it('appears, and puts the menu back on all', async () => {
    renderSearch();
    const menu = screen.getByRole<HTMLSelectElement>('combobox');

    await fireEvent.change(menu, { target: { value: choice } });
    const button = clearButton();
    expect(button, 'no Clear button while the menu filters the list').not.toBeNull();

    await fireEvent.click(button!);
    expect(menu.value).toBe('all');
  });
});
