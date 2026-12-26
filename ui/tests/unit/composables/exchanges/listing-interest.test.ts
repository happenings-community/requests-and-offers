import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const { state, hash, showToast } = vi.hoisted(() => ({
  state: {
    failRead: false,
    interests: [] as unknown[],
    gate: null as Promise<void> | null,
    slowBy: 0,
    lookups: [] as number[],
    lookup: null as ((user: number) => Promise<unknown>) | null,
    profile: { name: 'Agent 2' } as { name: string } | null
  },
  hash: (n: number) => new Uint8Array([n, n, n, n]),
  showToast: vi.fn()
}));

type Token = { kind: string; user?: number };

vi.mock('$lib/stores/exchanges.store.svelte', () => ({
  default: { getInterestsForListing: (): Token => ({ kind: 'interests' }) }
}));
vi.mock('$lib/stores/users.store.svelte', () => ({
  default: {
    currentUser: { original_action_hash: hash(3) },
    getUserByActionHash: (user: Uint8Array): Token => ({ kind: 'user', user: user[0] })
  }
}));
vi.mock('$lib/utils/toast', () => ({ showToast }));
vi.mock('$lib/utils/effect', () => ({
  runEffect: async (token: Token) => {
    if (token.kind === 'interests') {
      const fails = state.failRead;
      const answer = state.interests;
      if (state.gate) await state.gate;
      if (fails) throw new Error('read failed');
      if (state.slowBy) await new Promise((resolve) => setTimeout(resolve, state.slowBy));
      return answer;
    }
    state.lookups.push(token.user!);
    return state.lookup ? state.lookup(token.user!) : state.profile;
  }
}));

import {
  INTEREST_POLL_MS,
  useListingInterest
} from '$lib/composables/domain/exchanges/useListingInterest.svelte';

const interestBy = (user: number) => ({
  interest_hash: hash(20 + user),
  listing: hash(1),
  listing_type: 'Offer',
  user: hash(user),
  created_at: 1
});

describe('useListingInterest reads (#344)', () => {
  beforeEach(() => {
    state.failRead = false;
    state.interests = [];
    showToast.mockClear();
  });

  const make = () => useListingInterest({ listingHash: () => hash(1), listingType: () => 'Offer' });

  it('lists everyone interested except me, once read', async () => {
    state.interests = [interestBy(3), interestBy(4)];
    const interest = make();
    await interest.load();
    expect(interest.loaded).toBe(true);
    expect(interest.loadError).toBeNull();
    expect(interest.others.map((i) => i.user)).toEqual([hash(4)]);
  });

  it('marks a failed first read as unknown, not as nobody interested', async () => {
    state.failRead = true;
    const interest = make();
    await interest.load();
    expect(interest.loaded).toBe(false);
    expect(interest.loadError).not.toBeNull();
  });

  it('shows a failed read rather than toasting it', async () => {
    // A toast fades and leaves the listing with no door; on My Listings it would be one
    // toast per card. The reason stays on the composable for the card to show.
    state.failRead = true;
    const interest = make();
    await interest.load();
    expect(showToast).not.toHaveBeenCalled();
    expect(interest.loadError).not.toBeNull();
  });

  it('clears the failure once a retry succeeds', async () => {
    state.failRead = true;
    const interest = make();
    await interest.load();
    state.failRead = false;
    state.interests = [interestBy(4)];
    await interest.load();
    expect(interest.loadError).toBeNull();
    expect(interest.others).toHaveLength(1);
  });
});

/** **An interest reaches the owner's open page** (#588), without a reload. */
describe('useListingInterest while the page stays open', () => {
  const make = () => useListingInterest({ listingHash: () => hash(1), listingType: () => 'Offer' });

  beforeEach(() => {
    vi.useFakeTimers();
    state.failRead = false;
    state.interests = [];
    state.gate = null;
    state.slowBy = 0;
    state.lookups = [];
    state.lookup = null;
    state.profile = { name: 'Agent 2' };
  });
  afterEach(() => vi.useRealTimers());

  it('shows an interest registered after the page was opened', async () => {
    const interest = make();
    await interest.load();
    const stop = interest.watch();
    state.interests = [interestBy(4)];
    await vi.advanceTimersByTimeAsync(INTEREST_POLL_MS);
    expect(interest.others).toHaveLength(1);
    expect(interest.personOf(interest.others[0])?.name).toBe('Agent 2');
    stop();
  });

  it('reads again when the window gets the focus back', async () => {
    const interest = make();
    await interest.load();
    const stop = interest.watch();
    state.interests = [interestBy(4)];
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(0);
    expect(interest.others).toHaveLength(1);
    stop();
  });

  it('stops once the page is left', async () => {
    const interest = make();
    await interest.load();
    interest.watch()();
    state.interests = [interestBy(4)];
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(INTEREST_POLL_MS * 3);
    expect(interest.others).toHaveLength(0);
  });

  it('keeps what it shows when a later read fails', async () => {
    state.interests = [interestBy(4)];
    const interest = make();
    await interest.load();
    const stop = interest.watch();
    state.failRead = true;
    await vi.advanceTimersByTimeAsync(INTEREST_POLL_MS);
    expect(interest.loadError).toBeNull();
    expect(interest.others).toHaveLength(1);
    stop();
  });

  it('shows it on a network slower than the re-reads', async () => {
    const interest = make();
    await interest.load();
    const stop = interest.watch();
    state.interests = [interestBy(4)];
    state.slowBy = INTEREST_POLL_MS + 5_000;
    await vi.advanceTimersByTimeAsync(INTEREST_POLL_MS * 6);
    expect(interest.others).toHaveLength(1);
    stop();
  });

  it('keeps the members in the order they registered, whatever order the answer has', async () => {
    const first = { ...interestBy(5), created_at: 1 };
    const second = { ...interestBy(4), created_at: 2 };
    state.interests = [first, second];
    const interest = make();
    await interest.load();
    const stop = interest.watch();
    state.interests = [second, first];
    await vi.advanceTimersByTimeAsync(INTEREST_POLL_MS);
    expect(interest.others.map((i) => i.user)).toEqual([hash(5), hash(4)]);
    stop();
  });

  it('names the others when one profile cannot be read', async () => {
    state.interests = [interestBy(4), interestBy(5)];
    state.lookup = async (user) => {
      if (user === 4) throw new Error('no answer');
      return { name: 'Agent 5' };
    };
    const interest = make();
    await interest.load();
    expect(interest.loadError).toBeNull();
    expect(interest.others.map((i) => interest.personOf(i)?.name)).toEqual([undefined, 'Agent 5']);
  });

  it('does not ask again for a profile it is still waiting for', async () => {
    state.interests = [interestBy(4)];
    state.lookup = () => new Promise(() => {});
    const interest = make();
    void interest.load();
    const stop = interest.watch();
    await vi.advanceTimersByTimeAsync(INTEREST_POLL_MS * 4);
    expect(state.lookups).toEqual([4]);
    stop();
  });

  it('names the member once their profile arrives', async () => {
    state.interests = [interestBy(4)];
    state.profile = null;
    const interest = make();
    await interest.load();
    expect(interest.personOf(interest.others[0])).toBeNull();
    const stop = interest.watch();
    state.profile = { name: 'Agent 2' };
    await vi.advanceTimersByTimeAsync(INTEREST_POLL_MS);
    expect(interest.personOf(interest.others[0])?.name).toBe('Agent 2');
    stop();
  });

  it('drops the failure of a load that a newer one has overtaken', async () => {
    const interest = make();
    let open = () => {};
    state.gate = new Promise((resolve) => (open = resolve));
    state.failRead = true;
    const first = interest.load();
    state.gate = null;
    state.failRead = false;
    state.interests = [interestBy(4)];
    await interest.load();
    open();
    await first;
    expect(interest.loadError).toBeNull();
    expect(interest.others).toHaveLength(1);
  });

  it('drops an answer that a newer read has overtaken', async () => {
    const interest = make();
    await interest.load();
    const stop = interest.watch();
    let open = () => {};
    state.gate = new Promise((resolve) => (open = resolve));
    await vi.advanceTimersByTimeAsync(INTEREST_POLL_MS); // asks, and gets no answer yet
    state.gate = null;
    state.interests = [interestBy(4)];
    await interest.load();
    open();
    await vi.advanceTimersByTimeAsync(0);
    expect(interest.others).toHaveLength(1);
    stop();
  });
});
