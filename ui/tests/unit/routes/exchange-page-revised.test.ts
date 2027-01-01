import { describe, it, expect, vi, beforeAll, beforeEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';

/**
 * **A revised proposal is declined or withdrawn, not accepted or countered** (Sam, 31
 * December). When the listing, or the offer named as the return, changed after a
 * proposal was made, the zome flags the exchange `revised` and refuses Accept and
 * Counter, so the page offers neither and says why: the terms need agreeing again.
 * **To make these go red:** show Accept or Counter whatever `revised` says.
 */

const { view, actions, trigger } = vi.hoisted(() => ({
  view: { state: 'proposed', iWroteIt: false, otherName: 'Bob', revised: true },
  actions: {
    decline: vi.fn(async () => true),
    withdraw: vi.fn(async () => true),
    cancel: vi.fn(async () => true),
    accept: vi.fn(async () => true)
  },
  trigger: vi.fn()
}));

vi.mock('@skeletonlabs/skeleton', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@skeletonlabs/skeleton')>()),
  getModalStore: () => ({ trigger }),
  getToastStore: () => ({ trigger: vi.fn() })
}));

vi.mock('$lib/composables/domain/exchanges/useExchangeDetails.svelte', () => ({
  useExchangeDetails: () => ({
    exchange: {
      agreement_hash: new Uint8Array(39),
      agreement: {
        primary: {},
        reciprocal: {},
        medium: null,
        terms: '',
        delivery_timeframe: { Preset: 'Flexible' }
      },
      status: 'Proposed',
      created_at: 0,
      get revised() {
        return view.revised;
      }
    },
    get other() {
      return { name: view.otherName };
    },
    listingTitle: 'Garden help',
    listingHref: '/offers/x',
    loadError: null,
    busy: false,
    me: new Uint8Array(39),
    role: 'provider',
    get iWroteIt() {
      return view.iWroteIt;
    },
    myDone: false,
    theirDone: false,
    myReview: undefined,
    myReviewText: undefined,
    theirReviewText: undefined,
    stale: false,
    note: '',
    comment: '',
    rating: 0,
    watch: () => undefined,
    initialize: () => undefined,
    counter: () => Promise.resolve(undefined),
    complete: vi.fn(),
    review: vi.fn(),
    ...actions
  })
}));

vi.mock('$lib/utils/exchange-ui', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/utils/exchange-ui')>()),
  exchangeState: () => view.state,
  closureOf: () => null,
  counterpartyOf: () => new Uint8Array(39),
  termLabel: () => 'One hour',
  statusLabel: () => 'Proposed',
  exchangeStatusVariant: () => 'variant-soft'
}));

vi.mock('$lib/components/exchanges/ReachPerson.svelte', async () => ({
  default: (await import('../../mocks/Empty.svelte')).default
}));

let Page: typeof import('../../../src/routes/(public)/exchanges/[id]/+page.svelte').default;

beforeAll(async () => {
  ({ default: Page } = await import('../../../src/routes/(public)/exchanges/[id]/+page.svelte'));
}, 60_000);

beforeEach(() => {
  cleanup();
  view.state = 'proposed';
});

describe('a revised proposal', () => {
  it('offers the member it was sent to Decline, and neither Accept nor Counter', () => {
    view.iWroteIt = false;
    view.revised = true;
    render(Page);
    expect(screen.getByTestId('revised').textContent).toContain('Revised');
    expect(screen.getByTestId('revised').textContent).toContain('decline it and propose again');
    expect(screen.queryByRole('button', { name: 'Accept and form agreement' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Counter' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Decline' })).toBeTruthy();
  });

  it('tells its writer to withdraw it and propose again', () => {
    view.iWroteIt = true;
    view.revised = true;
    render(Page);
    expect(screen.getByTestId('revised').textContent).toContain('withdraw it and propose again');
    expect(screen.getByRole('button', { name: 'Withdraw proposal' })).toBeTruthy();
  });

  it('is not shown on a proposal whose terms have not moved, which keeps Accept and Counter', () => {
    view.iWroteIt = false;
    view.revised = false;
    render(Page);
    expect(screen.queryByTestId('revised')).toBeNull();
    expect(screen.getByRole('button', { name: 'Accept and form agreement' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Counter' })).toBeTruthy();
  });
});
