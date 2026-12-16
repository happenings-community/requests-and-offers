import { describe, it, expect, vi, afterEach } from 'vitest';
import {
  ROUTES,
  initializeCoordination,
  isCoordinationInitialized,
  type CoordinationBus,
  type CoordinationRoute
} from '$lib/stores/store-coordination';
import { storeEventBus } from '$lib/stores/storeEvents';

/**
 * **Coordination initialises once, and a second call is a no-op** (Phase 1, PR 1.1).
 *
 * The root layout calls `initializeCoordination()` in an `$effect`. If a remount or a second
 * caller subscribed the routes again, every cross-domain reaction would run twice per event,
 * which for the hREA reactions means two agents or two proposals for one emit.
 */

/** A bus that counts subscriptions and their removal. */
function countingBus() {
  const live = new Set<symbol>();
  let subscribed = 0;
  const bus: CoordinationBus = {
    on: (() => {
      const id = Symbol();
      live.add(id);
      subscribed++;
      return () => live.delete(id);
    }) as CoordinationBus['on']
  };
  return { bus, live: () => live.size, subscribed: () => subscribed };
}

const route: CoordinationRoute = (bus) => bus.on('user:accepted', () => {});

let disposers: Array<() => void> = [];
const init = (...args: Parameters<typeof initializeCoordination>) => {
  const dispose = initializeCoordination(...args);
  disposers.push(dispose);
  return dispose;
};

afterEach(() => {
  disposers.forEach((dispose) => dispose());
  disposers = [];
});

describe('store coordination', () => {
  it('starts with an empty routing table, so wiring it moves no reaction', () => {
    expect(ROUTES).toEqual([]);
  });

  it('is not running until initialised', () => {
    expect(isCoordinationInitialized()).toBe(false);
  });

  it('subscribes each route once', () => {
    const { bus, live, subscribed } = countingBus();
    init(bus, [route, route]);
    expect(isCoordinationInitialized()).toBe(true);
    expect(subscribed()).toBe(2);
    expect(live()).toBe(2);
  });

  it('is idempotent: a second call subscribes nothing and returns the same disposer', () => {
    const { bus, live, subscribed } = countingBus();
    const first = init(bus, [route]);
    const second = init(bus, [route]);
    const third = init();
    expect(second).toBe(first);
    expect(third).toBe(first);
    expect(subscribed()).toBe(1);
    expect(live()).toBe(1);
  });

  it('a route runs once per emit, however many times coordination is initialised', () => {
    const handler = vi.fn();
    const userAccepted: CoordinationRoute = (bus) => bus.on('user:accepted', handler);
    init(storeEventBus, [userAccepted]);
    init(storeEventBus, [userAccepted]);
    storeEventBus.emit('user:accepted', { user: {} as never });
    expect(handler).toHaveBeenCalledTimes(1);
  });

  it('the disposer unsubscribes every route and allows a fresh initialisation', () => {
    const { bus, live, subscribed } = countingBus();
    const dispose = init(bus, [route, route]);
    dispose();
    expect(live()).toBe(0);
    expect(isCoordinationInitialized()).toBe(false);

    const again = init(bus, [route]);
    expect(again).not.toBe(dispose);
    expect(subscribed()).toBe(3);
    expect(live()).toBe(1);
  });

  it('a stale disposer does not tear down a later initialisation', () => {
    const { bus, live } = countingBus();
    const stale = init(bus, [route]);
    stale();
    init(bus, [route]);
    stale();
    expect(isCoordinationInitialized()).toBe(true);
    expect(live()).toBe(1);
  });

  it('with the real table, initialising subscribes nothing on the application bus', () => {
    const on = vi.spyOn(storeEventBus, 'on');
    init();
    expect(on).not.toHaveBeenCalled();
    on.mockRestore();
  });
});
