import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const state = vi.hoisted(() => ({ profileRead: 'failed', reads: 0, fails: true }));

vi.mock('$lib/stores/users.store.svelte', () => ({
  default: {
    get profileRead() {
      return state.profileRead;
    },
    refreshCurrentUser: () => 'refresh'
  }
}));
vi.mock('$lib/utils/effect', () => ({
  runEffect: async () => {
    state.reads += 1;
    if (state.fails) throw new Error('no answer');
    state.profileRead = 'found';
  }
}));

import {
  PROFILE_RETRY_MS,
  useProfileRetry
} from '$lib/composables/domain/users/useProfileRetry.svelte';

describe('retrying a profile read that was not answered', () => {
  let stop: () => void;

  beforeEach(() => {
    vi.useFakeTimers();
    Object.assign(state, { profileRead: 'failed', reads: 0, fails: true });
    stop = useProfileRetry().start();
  });
  afterEach(() => {
    stop();
    vi.useRealTimers();
  });

  it('tries again on each tick until it is answered, then stops reading', async () => {
    await vi.advanceTimersByTimeAsync(PROFILE_RETRY_MS * 2);
    expect(state.reads).toBe(2);
    state.fails = false;
    await vi.advanceTimersByTimeAsync(PROFILE_RETRY_MS);
    expect(state.profileRead).toBe('found');
    await vi.advanceTimersByTimeAsync(PROFILE_RETRY_MS * 4);
    expect(state.reads).toBe(3);
  });

  it.each(['focus', 'online'])('tries at once on %s', async (event) => {
    window.dispatchEvent(new Event(event));
    await vi.advanceTimersByTimeAsync(0);
    expect(state.reads).toBe(1);
  });

  it.each(['unread', 'found', 'absent'])('does nothing while the read is %s', async (read) => {
    state.profileRead = read;
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(PROFILE_RETRY_MS * 2);
    expect(state.reads).toBe(0);
  });

  it('stops when told to', async () => {
    stop();
    window.dispatchEvent(new Event('online'));
    await vi.advanceTimersByTimeAsync(PROFILE_RETRY_MS * 2);
    expect(state.reads).toBe(0);
  });
});
