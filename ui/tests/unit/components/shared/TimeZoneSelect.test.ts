import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/svelte';

vi.mock('@skeletonlabs/skeleton', () => ({ popup: () => ({}) }));

import TimeZoneSelect from '$lib/components/shared/TimeZoneSelect.svelte';

const open = async (props: Record<string, unknown> = {}) => {
  render(TimeZoneSelect, { id: 'tz', ...props });
  const box = screen.getByRole('combobox') as HTMLInputElement;
  await fireEvent.focus(box);
  return box;
};
const type = (box: HTMLInputElement, value: string) => fireEvent.input(box, { target: { value } });

describe('TimeZoneSelect', () => {
  it('says what can be typed', async () => {
    expect((await open()).placeholder).toBe('Type a city or UTC offset');
  });

  it('finds Montreal, and stores the zone’s id', async () => {
    const onchange = vi.fn();
    const box = await open({ onchange });
    await type(box, 'montreal');

    const options = screen.getAllByRole('option', { hidden: true });
    expect(options).toHaveLength(1);
    expect(options[0].textContent).toMatch(/Toronto, Montreal \(UTC-0[45]:00\)\s*America\/Toronto/);

    await fireEvent.keyDown(box, { key: 'Enter' });
    expect(onchange).toHaveBeenCalledWith('America/Toronto');
    expect(box.value).toMatch(/^America\/Toronto \(UTC/);
  });

  it('tells a screen reader how many match as the search changes, and nothing before', async () => {
    const box = await open();
    const status = screen.getByRole('status');
    expect(status.textContent).toBe('');

    await type(box, 'montreal');
    expect(status.textContent).toBe('1 time zone matches');
    await type(box, 'europe/');
    expect(status.textContent).toMatch(/^\d+ time zones match$/);
    await type(box, 'atlantis');
    expect(status.textContent).toBe('No time zone matches');

    await fireEvent.keyDown(box, { key: 'Escape' });
    expect(status.textContent).toBe('');
  });
});
