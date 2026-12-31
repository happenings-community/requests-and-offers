import { describe, it, expect, vi, beforeEach } from 'vitest';

const state = vi.hoisted(() => ({
  currentUser: null as null | {
    original_action_hash: Uint8Array;
    status?: { status_type: string; reason?: string };
  },
  latest: null as null | { status_type: string; reason?: string },
  refreshed: 0,
  refreshFails: false,
  // What a successful refresh loads into the current user, when set.
  onRefresh: null as null | (() => void)
}));

vi.mock('$lib/stores/users.store.svelte', () => ({
  default: {
    get currentUser() {
      return state.currentUser;
    },
    refreshCurrentUser: () => {
      state.refreshed += 1;
      return 'refresh';
    }
  }
}));

vi.mock('$lib/stores/administration.store.svelte', () => ({
  default: { getLatestStatusForEntity: () => 'status' }
}));

// The administration zome's signals: the handler the watch registers, to call by hand.
const signals = vi.hoisted(() => ({ handler: null as null | ((payload: unknown) => void) }));
vi.mock('$lib/services/HolochainClientService.svelte', () => ({
  default: {
    onZomeSignal: (_zome: string, handler: (payload: unknown) => void) => {
      signals.handler = handler;
      return () => {
        signals.handler = null;
      };
    }
  }
}));

// The store methods return effects; here they are tokens resolved by this stub.
vi.mock('$lib/utils/effect', () => ({
  runEffect: async (token: string) => {
    if (token === 'refresh' && state.refreshFails) throw new Error('no answer');
    if (token === 'refresh') state.onRefresh?.();
    return token === 'status' ? state.latest : null;
  }
}));

import {
  APPROVAL_POLL_MS,
  approvalChange,
  newInformationRequest,
  useApprovalWatch
} from '$lib/composables/domain/users/useApprovalWatch.svelte';

const pendingUser = () => ({
  original_action_hash: new Uint8Array([1, 2, 3]),
  status: { status_type: 'pending' }
});

describe('approvalChange', () => {
  it('is accepted when a pending member is accepted', () => {
    expect(approvalChange('pending', 'accepted')).toBe('accepted');
  });

  it('is left-pending when a pending member is rejected or suspended', () => {
    expect(approvalChange('pending', 'rejected')).toBe('left-pending');
    expect(approvalChange('pending', 'suspended indefinitely')).toBe('left-pending');
  });

  it('is nothing while still pending, or for a member who was not pending', () => {
    expect(approvalChange('pending', 'pending')).toBeNull();
    expect(approvalChange('pending', undefined)).toBeNull();
    expect(approvalChange('accepted', 'suspended temporarily')).toBeNull();
    expect(approvalChange(undefined, 'accepted')).toBeNull();
  });
});

describe('useApprovalWatch', () => {
  beforeEach(() => {
    state.currentUser = pendingUser();
    state.latest = null;
    state.refreshed = 0;
    state.refreshFails = false;
    state.onRefresh = null;
  });

  it('calls onAccepted once when the pending member is accepted', async () => {
    const onAccepted = vi.fn();
    const watch = useApprovalWatch({ onAccepted });
    state.latest = { status_type: 'accepted' };
    await watch.check();
    await watch.check();
    expect(onAccepted).toHaveBeenCalledTimes(1);
  });

  it('calls onAccepted once when two checks overlap', async () => {
    const onAccepted = vi.fn();
    const watch = useApprovalWatch({ onAccepted });
    state.latest = { status_type: 'accepted' };
    // A focus event while a tick is still waiting for its answer.
    await Promise.all([watch.check(), watch.check()]);
    expect(onAccepted).toHaveBeenCalledTimes(1);
  });

  it('keeps trying when the refresh after a rejection fails', async () => {
    const watch = useApprovalWatch({ onAccepted: vi.fn() });
    state.latest = { status_type: 'rejected' };
    state.refreshFails = true;
    await watch.check();
    state.refreshFails = false;
    await watch.check();
    expect(state.refreshed).toBe(2);
  });

  it('does nothing while the member is still pending', async () => {
    const onAccepted = vi.fn();
    state.latest = { status_type: 'pending' };
    await useApprovalWatch({ onAccepted }).check();
    expect(onAccepted).not.toHaveBeenCalled();
    expect(state.refreshed).toBe(0);
  });

  it('refreshes the current user when the pending member is rejected', async () => {
    const onAccepted = vi.fn();
    state.latest = { status_type: 'rejected' };
    await useApprovalWatch({ onAccepted }).check();
    expect(onAccepted).not.toHaveBeenCalled();
    expect(state.refreshed).toBe(1);
  });

  it('never polls for a member who is not pending', async () => {
    const onAccepted = vi.fn();
    state.currentUser = { ...pendingUser(), status: { status_type: 'accepted' } };
    state.latest = { status_type: 'accepted' };
    await useApprovalWatch({ onAccepted }).check();
    expect(onAccepted).not.toHaveBeenCalled();
  });

  it('stops polling once the member is accepted', async () => {
    vi.useFakeTimers();
    try {
      const onAccepted = vi.fn();
      const watch = useApprovalWatch({ onAccepted });
      state.latest = { status_type: 'pending' };
      watch.start();
      expect(watch.watching).toBe(true);
      state.latest = { status_type: 'accepted' };
      await vi.advanceTimersByTimeAsync(APPROVAL_POLL_MS);
      expect(onAccepted).toHaveBeenCalledTimes(1);
      expect(watch.watching).toBe(false);
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });

  it('checks at once when the deciding node signals a status change', async () => {
    vi.useFakeTimers();
    try {
      const onAccepted = vi.fn();
      const watch = useApprovalWatch({ onAccepted });
      state.latest = { status_type: 'pending' };
      watch.start();
      await vi.advanceTimersByTimeAsync(0);
      state.latest = { status_type: 'accepted' };
      // Another kind of signal does nothing; the status signal checks straight away,
      // long before the fallback poll.
      signals.handler?.({ type: 'EntryCreated' });
      await vi.advanceTimersByTimeAsync(0);
      expect(onAccepted).not.toHaveBeenCalled();
      signals.handler?.({ type: 'StatusChanged', hash: [], from: [] });
      await vi.advanceTimersByTimeAsync(0);
      expect(onAccepted).toHaveBeenCalledTimes(1);
      expect(signals.handler).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it('stops straight away for a member who is not pending', async () => {
    vi.useFakeTimers();
    try {
      state.currentUser = { ...pendingUser(), status: { status_type: 'accepted' } };
      const watch = useApprovalWatch({ onAccepted: vi.fn() });
      watch.start();
      await vi.advanceTimersByTimeAsync(0);
      expect(watch.watching).toBe(false);
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });

  // #329 again, seen on 2 November: a member who creates their profile in this
  // page load can have a current user with no status (createUser does not load
  // it), and the watch skipped every tick, so the approval never showed.
  it('watches a profile created in this page load, whose status is not loaded yet', async () => {
    state.currentUser = { original_action_hash: new Uint8Array([1, 2, 3]) };
    state.onRefresh = () => {
      state.currentUser = pendingUser();
    };
    state.latest = { status_type: 'accepted' };
    const onAccepted = vi.fn();
    const watch = useApprovalWatch({ onAccepted });
    await watch.check();
    expect(state.refreshed).toBe(1);
    expect(onAccepted).toHaveBeenCalledTimes(1);
  });

  it('tries again on the next tick when loading that status fails', async () => {
    state.currentUser = { original_action_hash: new Uint8Array([1, 2, 3]) };
    state.refreshFails = true;
    const onAccepted = vi.fn();
    const watch = useApprovalWatch({ onAccepted });
    await watch.check();
    expect(onAccepted).not.toHaveBeenCalled();
    state.refreshFails = false;
    state.onRefresh = () => {
      state.currentUser = pendingUser();
    };
    state.latest = { status_type: 'accepted' };
    await watch.check();
    expect(onAccepted).toHaveBeenCalledTimes(1);
  });

  it('keeps waiting while the profile is still loading', async () => {
    vi.useFakeTimers();
    try {
      state.currentUser = null;
      const watch = useApprovalWatch({ onAccepted: vi.fn() });
      const stop = watch.start();
      await vi.advanceTimersByTimeAsync(APPROVAL_POLL_MS);
      expect(watch.watching).toBe(true);
      // A second start must not add a second timer.
      watch.start();
      expect(vi.getTimerCount()).toBe(1);
      stop();
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('newInformationRequest', () => {
  it('is the request when a pending status carries one not yet seen', () => {
    expect(newInformationRequest(undefined, 'pending', 'Please add a bio')).toBe(
      'Please add a bio'
    );
    expect(newInformationRequest('Old request', 'pending', 'New request')).toBe('New request');
  });

  it('is nothing for a request already seen, a blank one, or a status that is not pending', () => {
    expect(newInformationRequest('Please add a bio', 'pending', ' Please add a bio ')).toBeNull();
    expect(newInformationRequest(undefined, 'pending', '   ')).toBeNull();
    expect(newInformationRequest(undefined, 'pending', undefined)).toBeNull();
    expect(newInformationRequest(undefined, 'rejected', 'Not a fit')).toBeNull();
  });
});

describe('useApprovalWatch information requests (#331)', () => {
  beforeEach(() => {
    state.currentUser = pendingUser();
    state.latest = null;
    state.refreshed = 0;
    state.refreshFails = false;
    state.onRefresh = null;
  });

  it('announces a new request once, refreshes the profile, and keeps watching', async () => {
    vi.useFakeTimers();
    try {
      const onInformationRequested = vi.fn();
      const watch = useApprovalWatch({ onAccepted: vi.fn(), onInformationRequested });
      state.latest = { status_type: 'pending', reason: 'Please add a bio' };
      watch.start();
      await vi.advanceTimersByTimeAsync(0);
      await vi.advanceTimersByTimeAsync(APPROVAL_POLL_MS);
      expect(onInformationRequested).toHaveBeenCalledTimes(1);
      expect(onInformationRequested).toHaveBeenCalledWith('Please add a bio');
      expect(state.refreshed).toBeGreaterThanOrEqual(1);
      expect(watch.watching).toBe(true);
      watch.start()();
    } finally {
      vi.useRealTimers();
    }
  });

  it('announces a second, different request', async () => {
    const onInformationRequested = vi.fn();
    const watch = useApprovalWatch({ onAccepted: vi.fn(), onInformationRequested });
    state.latest = { status_type: 'pending', reason: 'First' };
    await watch.check();
    state.latest = { status_type: 'pending', reason: 'Second' };
    await watch.check();
    expect(onInformationRequested.mock.calls).toEqual([['First'], ['Second']]);
  });

  it('does not announce a request the member already has', async () => {
    const onInformationRequested = vi.fn();
    state.currentUser = {
      ...pendingUser(),
      status: { status_type: 'pending', reason: 'Please add a bio' }
    };
    state.latest = { status_type: 'pending', reason: 'Please add a bio' };
    await useApprovalWatch({ onAccepted: vi.fn(), onInformationRequested }).check();
    expect(onInformationRequested).not.toHaveBeenCalled();
  });
});
