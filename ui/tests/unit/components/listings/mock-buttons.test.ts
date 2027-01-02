import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { Effect as E } from 'effect';

/**
 * The mock buttons of the offer and request forms, pressed with nothing ticked (#581). The form
 * used to submit no service type at all, and the member read a TypeError.
 */

const toast = vi.hoisted(() => vi.fn());
const mockedListingTerms = vi.hoisted(() => vi.fn());
const stub = vi.hoisted(() => async () => ({
  default: (await import('../../../mocks/Empty.svelte')).default
}));

vi.mock('@skeletonlabs/skeleton', async () => ({
  InputChip: (await import('../../../mocks/Empty.svelte')).default,
  getToastStore: () => ({ trigger: toast }),
  getModalStore: () => ({ trigger: vi.fn(), close: vi.fn() })
}));
vi.mock('$lib/components/shared/TimeZoneSelect.svelte', stub);
vi.mock('$lib/components/shared/MarkdownToolbar.svelte', stub);
vi.mock('@/lib/components/service-types/ServiceTypeSelector.svelte', stub);
vi.mock('@/lib/components/mediums-of-exchange/MediumOfExchangeSelector.svelte', stub);
vi.mock('@/lib/components/mediums-of-exchange/MediumOfExchangeSuggestionForm.svelte', stub);
vi.mock('$lib/services/devFeatures.service', () => ({ shouldShowMockButtons: () => true }));
vi.mock('$lib/utils/load-mocks', () => ({
  loadMocks: async () => ({
    mockedListingTerms,
    createMockedOffers: async () => [{ title: 'A mocked listing' }],
    createMockedRequests: async () => [{ title: 'A mocked listing' }]
  })
}));
vi.mock('$lib/stores/users.store.svelte', () => ({ default: { currentUser: null } }));
vi.mock('$lib/stores/organizations.store.svelte', () => ({
  default: { getUserOrganizations: () => E.succeed([]) }
}));
vi.mock('$lib/stores/offers.store.svelte', () => ({
  default: { getUserOffers: () => E.succeed([]) }
}));
vi.mock('$lib/stores/mediums_of_exchange.store.svelte', () => ({
  default: { approvedMediumsOfExchange: [], getApprovedMediumsOfExchange: () => E.succeed([]) }
}));

const { default: OfferForm } = await import('$lib/components/offers/OfferForm.svelte');
const { default: RequestForm } = await import('$lib/components/requests/RequestForm.svelte');

const serviceType = new Uint8Array(39).fill(1);
const medium = new Uint8Array(39).fill(2);

beforeEach(() => {
  toast.mockClear();
  mockedListingTerms.mockReset();
});

describe.each([
  ['offer', OfferForm, 'Create Mocked Offer'],
  ['request', RequestForm, 'Create Mock Request']
] as const)('the mock button of the %s form, with nothing ticked', (kind, Form, button) => {
  it('submits the service type and medium picked for it', async () => {
    mockedListingTerms.mockResolvedValue({ serviceType, mediums: [medium] });
    const onSubmit = vi.fn(async () => undefined);
    render(Form, { props: { mode: 'create', onSubmit } });

    await fireEvent.click(screen.getByRole('button', { name: button }));

    await waitFor(() => expect(onSubmit, 'the form submitted nothing').toHaveBeenCalledOnce());
    expect(mockedListingTerms).toHaveBeenCalledWith({ serviceTypes: [], mediums: [] });
    expect(onSubmit).toHaveBeenCalledWith(
      expect.objectContaining({
        service_type_hash: serviceType,
        medium_of_exchange_hashes: [medium]
      }),
      undefined
    );
  });

  it('says what is missing, and submits nothing, when no service type is approved', async () => {
    mockedListingTerms.mockRejectedValue(new Error('approve a service type first'));
    const onSubmit = vi.fn(async () => undefined);
    render(Form, { props: { mode: 'create', onSubmit } });

    await fireEvent.click(screen.getByRole('button', { name: button }));

    await waitFor(() => expect(toast, 'no message was shown').toHaveBeenCalledOnce());
    expect(toast.mock.calls[0][0].message).toBe(
      `Could not create a mocked ${kind}: approve a service type first`
    );
    expect(onSubmit).not.toHaveBeenCalled();
  });
});
