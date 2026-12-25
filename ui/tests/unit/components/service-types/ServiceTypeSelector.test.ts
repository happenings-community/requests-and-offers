import { describe, expect, it, vi } from 'vitest';
import { render, fireEvent } from '@testing-library/svelte';
import type { ActionHash } from '@holochain/client';
import { createMockActionHash } from '../../test-helpers';

const { approved } = vi.hoisted(() => ({ approved: [] as Array<Record<string, unknown>> }));

const fixtures = [
  {
    original_action_hash: createMockActionHash('web'),
    previous_action_hash: createMockActionHash('web'),
    name: 'Web Development',
    description: 'Sites and apps',
    technical: true,
    status: 'approved',
    created_at: 1,
    updated_at: 1
  },
  {
    original_action_hash: createMockActionHash('design'),
    previous_action_hash: createMockActionHash('design'),
    name: 'Graphic Design',
    description: 'Logos',
    technical: false,
    status: 'approved',
    created_at: 2,
    updated_at: 2
  }
];
approved.push(...fixtures);

vi.mock('@skeletonlabs/skeleton', () => ({
  getToastStore: () => ({ trigger: vi.fn() })
}));
vi.mock('$lib/stores/serviceTypes.store.svelte', () => ({
  default: { approvedServiceTypes: approved, getApprovedServiceTypes: () => undefined }
}));
vi.mock('$lib/utils/effect', () => ({ runEffect: <T>(value: T) => value }));

import ServiceTypeSelector from '$lib/components/service-types/ServiceTypeSelector.svelte';

const options = async (container: HTMLElement) => {
  await vi.waitFor(() => {
    if (
      container.querySelectorAll(
        'label.label input[type="radio"], label.label input[type="checkbox"]'
      ).length < approved.length
    )
      throw new Error('not loaded');
  });
  return [
    ...container.querySelectorAll<HTMLInputElement>(
      'label.label input[type="radio"], label.label input[type="checkbox"]'
    )
  ];
};

describe('ServiceTypeSelector', () => {
  it('a listing picks one service type with radio buttons sharing one group', async () => {
    const { container } = render(ServiceTypeSelector, { single: true, id: 'offer-service-types' });
    const inputs = await options(container);
    expect(inputs.map((i) => i.type)).toEqual(['radio', 'radio']);
    expect(new Set(inputs.map((i) => i.name))).toEqual(new Set(['offer-service-types-choice']));
  });

  it('picking a second service type replaces the first', async () => {
    // The selector is controlled: like OfferForm, the parent feeds each pick back in.
    let selected: ActionHash[] = [];
    const view = render(ServiceTypeSelector, {
      single: true,
      id: 'offer-service-types',
      onSelectionChange: (hashes: ActionHash[]) => {
        selected = hashes;
        void view.rerender({ selectedServiceTypes: hashes });
      }
    });
    const [first, second] = await options(view.container);
    await fireEvent.click(first);
    await fireEvent.click(second);
    expect(selected).toHaveLength(1);
    await vi.waitFor(async () => {
      const checked = (await options(view.container)).filter((i) => i.checked);
      expect(checked.map((i) => i.value)).toEqual([second.value]);
    });
  });

  it('keeps checkboxes when several service types may be picked', async () => {
    const { container } = render(ServiceTypeSelector, {});
    const inputs = await options(container);
    expect(inputs.map((i) => i.type)).toEqual(['checkbox', 'checkbox']);
    expect(inputs.every((i) => !i.name)).toBe(true);
  });

  it('names the search box and the radio group for a screen reader, and says a pick is required', async () => {
    const { container, getByRole } = render(ServiceTypeSelector, {
      single: true,
      required: true,
      label: 'Service Type'
    });
    await options(container);
    expect(getByRole('textbox', { name: 'Search service types...' })).toBeTruthy();
    const group = getByRole('radiogroup', { name: 'Service Type' });
    expect(group.getAttribute('aria-required')).toBe('true');
  });

  it('keeps the pick when the text around the options is clicked', async () => {
    const onSelectionChange = vi.fn();
    const { container, getByText } = render(ServiceTypeSelector, {
      single: true,
      selectedServiceTypes: [fixtures[0].original_action_hash],
      onSelectionChange
    });
    await options(container);
    onSelectionChange.mockClear();
    await fireEvent.click(getByText(/Pick the one service this listing is about/));
    expect(onSelectionChange).not.toHaveBeenCalled();
    expect((await options(container)).filter((i) => i.checked)).toHaveLength(1);
  });

  it('the chip drops the pick, and it can be picked again', async () => {
    let selected: ActionHash[] = [fixtures[0].original_action_hash];
    const view = render(ServiceTypeSelector, {
      single: true,
      selectedServiceTypes: selected,
      onSelectionChange: (hashes: ActionHash[]) => {
        selected = hashes;
        void view.rerender({ selectedServiceTypes: hashes });
      }
    });
    await options(view.container);
    await fireEvent.click(view.getByTitle('Remove Web Development'));
    expect(selected).toEqual([]);
    const [first] = await options(view.container);
    await vi.waitFor(() => expect(first.checked).toBe(false));
    await fireEvent.click(first);
    expect(selected).toHaveLength(1);
  });
});
