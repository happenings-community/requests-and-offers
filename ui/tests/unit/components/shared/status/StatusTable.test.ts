import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render, screen } from '@testing-library/svelte';
import StatusTable from '$lib/components/shared/status/StatusTable.svelte';
import type { Revision } from '$lib/types/ui';

/**
 * Status History (#514): each row's text used to take its status colour, down to 1.2:1 on
 * the pale table. The text now keeps one readable colour and a chip carries the status.
 * The component draws every revision twice, as a table row and as a phone card, and the
 * stylesheet shows one of them, so each chip is expected twice here.
 */

const RECORDED_AT = Date.parse('2020-01-01T12:00:00Z') * 1000;
const ONE_WEEK = 7 * 24 * 60 * 60 * 1_000_000;

const revision = (status: Partial<Revision['status']>): Revision =>
  ({
    status: { reason: 'A reason', ...status },
    timestamp: RECORDED_AT,
    entity: { name: 'Robin Example' }
  }) as unknown as Revision;

const everyStatus = [
  revision({ status_type: 'pending' }),
  revision({ status_type: 'accepted' }),
  revision({ status_type: 'rejected' }),
  revision({ status_type: 'suspended temporarily', suspended_until: RECORDED_AT + ONE_WEEK }),
  revision({ status_type: 'suspended indefinitely' })
];

const chips = () =>
  screen.getAllByTestId('history-status').map((chip) => ({
    label: chip.textContent,
    variant: [...chip.classList].find((name) => name.startsWith('variant-'))
  }));

afterEach(cleanup);

describe('StatusTable', () => {
  it('gives the text of every row and card the same colour, whatever the status', () => {
    const { container } = render(StatusTable, { props: { statusHistory: everyStatus } });

    const rowClasses = [...container.querySelectorAll('tbody tr')].map((row) => row.className);
    expect(rowClasses).toHaveLength(everyStatus.length);
    expect(new Set(rowClasses).size, `rows differ by status: ${rowClasses.join(' | ')}`).toBe(1);

    const cardClasses = [...container.querySelectorAll('.card')].map((card) =>
      [...card.querySelectorAll('div')].map((block) => block.className).join(' / ')
    );
    expect(cardClasses).toHaveLength(everyStatus.length);
    expect(new Set(cardClasses).size, `cards differ by status: ${cardClasses.join(' | ')}`).toBe(1);
  });

  it.each([
    ['pending', 'Pending', 'variant-soft-warning'],
    ['accepted', 'Accepted', 'variant-soft-success'],
    ['rejected', 'Rejected', 'variant-soft-error'],
    ['archived', 'Archived', 'variant-soft-surface'],
    ['suspended indefinitely', 'Suspended indefinitely', 'variant-soft-error']
  ] as const)('shows "%s" as a chip reading "%s"', (status_type, label, variant) => {
    render(StatusTable, { props: { statusHistory: [revision({ status_type })] } });
    expect(chips()).toEqual([
      { label, variant },
      { label, variant }
    ]);
  });

  it('still shows a temporary suspension as one after it has ended', () => {
    // On the profile an ended suspension reads "In review"; the history says what was decided.
    const ended = revision({
      status_type: 'suspended temporarily',
      suspended_until: RECORDED_AT + ONE_WEEK
    });
    render(StatusTable, { props: { statusHistory: [ended] } });
    const expected = { label: 'Suspended temporarily', variant: 'variant-soft-error' };
    expect(chips()).toEqual([expected, expected]);
  });

  it('shows N/A and no chip for a revision whose status is missing', () => {
    const withoutStatus = { ...revision({}), status: undefined } as unknown as Revision;
    const { container } = render(StatusTable, { props: { statusHistory: [withoutStatus] } });
    expect(screen.queryAllByTestId('history-status')).toEqual([]);
    expect(container.querySelector('tbody td:nth-child(3)')?.textContent?.trim()).toBe('N/A');
  });

  it('says so when there is no history, in the colour of the text around it', () => {
    // It sits on the window's surface-500 in light mode, where a surface grey vanishes.
    render(StatusTable, { props: { statusHistory: [] } });
    expect(screen.getByText('No status history found.').className).not.toMatch(/text-surface/);
  });
});
