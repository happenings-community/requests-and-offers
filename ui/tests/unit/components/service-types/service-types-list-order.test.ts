import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, cleanup, within } from '@testing-library/svelte';

/**
 * Anita's design review of the service types list (December 2026): the list reads A to Z,
 * and whether a service is technical sits behind its name rather than in a column of its own.
 */

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

const { default: ServiceTypesTable } = await import(
  '$lib/components/service-types/ServiceTypesTable.svelte'
);

const st = (name: string, technical: boolean, fill: number) =>
  ({
    name,
    description: `${name} services.`,
    technical,
    status: 'approved',
    original_action_hash: new Uint8Array(39).fill(fill),
    previous_action_hash: new Uint8Array(39).fill(fill)
  }) as never;

// Mixed technical and non-technical, out of order, as the network returns them.
const types = [
  st('Website Review', false, 1),
  st('Backend Developer', true, 2),
  st('Mentor', false, 3),
  st('Editing', false, 4),
  st('Rust Developer', true, 5)
];

const show = (enableSorting: boolean) =>
  render(ServiceTypesTable, {
    props: {
      serviceTypes: types,
      filteredServiceTypes: types,
      totalFilteredCount: types.length,
      isLoading: false,
      error: null,
      onDeleteServiceType: () => undefined,
      onRetry: () => undefined,
      enableSorting,
      showActions: false
    }
  });

const names = () =>
  screen
    .getAllByRole('row')
    .slice(1)
    .map((row) => within(row).getAllByRole('button')[0].textContent?.trim());

beforeEach(() => cleanup());

describe('the service types list', () => {
  it('reads A to Z by name, technical and non-technical together', () => {
    show(true);
    expect(names()).toEqual([
      'Backend Developer',
      'Editing',
      'Mentor',
      'Rust Developer',
      'Website Review'
    ]);
  });

  it('says whether each service is technical right after its name, in the same cell', () => {
    show(true);
    const rows = screen.getAllByRole('row').slice(1);
    const kinds = rows.map((row) => {
      const cell = within(row).getAllByRole('cell')[0];
      return within(cell).getByTestId('service-type-kind').textContent?.trim();
    });
    expect(kinds).toEqual([
      'Technical',
      'Non-Technical',
      'Non-Technical',
      'Technical',
      'Non-Technical'
    ]);
  });

  it('has no separate Type column', () => {
    show(true);
    const headers = screen.getAllByRole('columnheader').map((h) => h.textContent?.trim() ?? '');
    expect(headers.some((h) => /^Type/.test(h))).toBe(false);
  });
});
