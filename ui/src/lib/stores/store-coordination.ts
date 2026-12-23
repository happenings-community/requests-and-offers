import { storeEventBus } from './storeEvents';

/**
 * **Every cross-domain reaction in the application, in one readable list.**
 *
 * Stores emit, coordination routes, components read reactive state and never subscribe
 * (`documentation/architecture/frontend-refactoring/02-store-coordination.md`). A reaction of
 * one domain to another domain's event is a route in `ROUTES`, and nowhere else: that is
 * invariant 4 of the refactoring design.
 *
 * The table is empty for now. The hREA reactions that live in `hrea.store`'s factory move
 * here in their own pull requests, grouped under comment headers by source domain; a store
 * method called only from here is named `handle*`, so the convention carries the meaning.
 *
 * A store subscribing to its own domain's lifecycle events, through `event-helpers`, is not
 * cross-domain and stays where it is.
 */

type Unsubscribe = () => void;

/** The bus a route subscribes on: the application's, or a fresh one in a test. */
export type CoordinationBus = Pick<typeof storeEventBus, 'on'>;

/** One cross-domain reaction: subscribes on the bus and returns its unsubscribe. */
export type CoordinationRoute = (bus: CoordinationBus) => Unsubscribe;

/** The routing table. Empty until the first reaction moves in. */
export const ROUTES: readonly CoordinationRoute[] = [];

let dispose: Unsubscribe | null = null;

/**
 * Subscribes every route, once. Called from the root layout.
 *
 * This module has a single owner: the root layout (`src/routes/+layout.svelte`), which calls it
 * at the top level of its script so routes are subscribed before any child initialises. Any
 * later caller gets the running disposer back, and its `bus` and `routes` arguments are
 * ignored; the arguments exist for tests, which dispose first.
 * The disposer is shared too: whoever calls it stops coordination for every caller, which is why
 * there is one owner.
 *
 * Idempotent: a second call while coordination is running subscribes nothing and returns the
 * same disposer, so a remounted layout or a second caller cannot double a reaction. The
 * disposer unsubscribes every route and lets a later call initialise again, for tests and HMR.
 */
export function initializeCoordination(
  bus: CoordinationBus = storeEventBus,
  routes: readonly CoordinationRoute[] = ROUTES
): Unsubscribe {
  if (dispose) return dispose;

  const subscriptions = routes.map((route) => route(bus));
  const disposer: Unsubscribe = () => {
    if (dispose !== disposer) return;
    subscriptions.forEach((unsubscribe) => unsubscribe());
    dispose = null;
  };
  dispose = disposer;
  return disposer;
}

/** Whether coordination is running: initialised and not yet disposed. */
export const isCoordinationInitialized = (): boolean => dispose !== null;
