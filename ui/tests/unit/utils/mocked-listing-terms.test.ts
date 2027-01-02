import { describe, it, expect, vi, beforeEach } from 'vitest';
import { Effect as E } from 'effect';

/**
 * The mock buttons on the offer and request forms, pressed with nothing ticked (#581). The
 * form passed `undefined` on as the service type, and the listing failed with a TypeError.
 */

const approved = vi.hoisted(() => ({
  serviceTypes: [] as { original_action_hash: Uint8Array }[],
  mediums: [] as { original_action_hash: Uint8Array }[]
}));

vi.mock('$lib/stores/serviceTypes.store.svelte', () => ({
  default: { getApprovedServiceTypes: () => E.sync(() => approved.serviceTypes) }
}));
vi.mock('$lib/stores/mediums_of_exchange.store.svelte', () => ({
  default: { getApprovedMediumsOfExchange: () => E.sync(() => approved.mediums) }
}));

import { mockedListingTerms } from '$lib/utils/mocks';

const hash = (byte: number) => new Uint8Array(39).fill(byte);

describe('mockedListingTerms', () => {
  beforeEach(() => {
    approved.serviceTypes = [{ original_action_hash: hash(1) }, { original_action_hash: hash(2) }];
    approved.mediums = [{ original_action_hash: hash(3) }];
  });

  it('keeps what is ticked', async () => {
    const terms = await mockedListingTerms({ serviceTypes: [hash(8)], mediums: [hash(9)] });
    expect(terms).toEqual({ serviceType: hash(8), mediums: [hash(9)] });
  });

  it('takes the first approved service type and medium when nothing is ticked', async () => {
    const terms = await mockedListingTerms({ serviceTypes: [], mediums: [] });
    expect(terms).toEqual({ serviceType: hash(1), mediums: [hash(3)] });
  });

  it('names no medium when none is approved: a listing may have none', async () => {
    approved.mediums = [];
    const terms = await mockedListingTerms({ serviceTypes: [hash(8)], mediums: [] });
    expect(terms).toEqual({ serviceType: hash(8), mediums: [] });
  });

  it('says what is missing when no service type is approved', async () => {
    approved.serviceTypes = [];
    await expect(mockedListingTerms({ serviceTypes: [], mediums: [] })).rejects.toThrow(
      'approve a service type first'
    );
  });
});
