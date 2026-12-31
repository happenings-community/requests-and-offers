/**
 * The invitations made to the current user that this device can still accept
 * (ruling 46), and accepting one. Accepting writes the user's own grant or
 * membership: nothing is given to anyone without their accepting it.
 */
import { Effect as E, pipe } from 'effect';
import {
  AdministrationServiceTag,
  AdministrationServiceLive,
  type InvitationView
} from '$lib/services/zomes/administration.service';
import holochainClientService, {
  HolochainClientServiceLive
} from '$lib/services/HolochainClientService.svelte';
import { runEffect } from '$lib/utils/effect';

const withService = <A>(
  use: (service: E.Effect.Success<typeof AdministrationServiceTag>) => E.Effect<A, unknown>
) =>
  pipe(
    AdministrationServiceTag,
    E.flatMap(use),
    E.provide(AdministrationServiceLive),
    E.provide(HolochainClientServiceLive)
  );

/** What an invitation offers, in words. */
export function describeInvitation(view: InvitationView): string {
  const offer = view.invitation.offer;
  // Two invitations from different organisations must read differently.
  const organisation = view.organization_name ? view.organization_name : 'an organisation';
  if ('Membership' in offer) return `Become a member of ${organisation}`;
  switch (offer.Role.role) {
    case 'admin':
      return 'Become an administrator of this network';
    case 'steward':
      return 'Become a steward of this network';
    case 'org_coordinator':
      return `Become a coordinator of ${organisation}`;
    default:
      return `Take up the ${offer.Role.role} role`;
  }
}

export function useMyInvitations() {
  let invitations = $state<InvitationView[]>([]);
  let loading = $state(true);
  let accepting = $state<string | null>(null);

  async function load(): Promise<void> {
    loading = true;
    try {
      invitations = await runEffect(withService((service) => service.getMyInvitations()));
    } catch (err) {
      console.error('Failed to load invitations:', err);
      invitations = [];
    } finally {
      loading = false;
    }
  }

  /** Accepts an invitation; `true` when it was accepted. */
  async function accept(view: InvitationView): Promise<boolean> {
    accepting = view.hash.toString();
    try {
      await runEffect(withService((service) => service.acceptInvitation(view.hash)));
      await load();
      return true;
    } catch (err) {
      console.error('Failed to accept invitation:', err);
      return false;
    } finally {
      accepting = null;
    }
  }

  return {
    get invitations() {
      return invitations;
    },
    get loading() {
      return loading;
    },
    get accepting() {
      return accepting;
    },
    load,
    accept
  };
}

/** The invitations not yet announced, in the order they were made. */
export function unannounced(
  invitations: readonly InvitationView[],
  announced: ReadonlySet<string>
): InvitationView[] {
  return invitations.filter((view) => !announced.has(view.hash.toString()));
}

/** Whether a signal from the administration zome says an invitation may be waiting. */
export function isInvitationWaiting(payload: unknown): boolean {
  return (
    typeof payload === 'object' &&
    payload !== null &&
    (payload as { type?: unknown }).type === 'InvitationWaiting'
  );
}

export interface UseInvitationWatchOptions {
  /** Whether the member has a profile to be invited by; nothing is read until then. */
  hasProfile: () => boolean;
  /** Called once for each invitation as it arrives. */
  onInvited: (view: InvitationView) => void;
}

/**
 * Watches for invitations made to the member (ruling 46), without polling:
 * invitations are rare. They are read when the app starts, when the window regains
 * focus, and when the inviter's device signals that one is waiting (`invite` sends a
 * remote signal to the invitee's devices). The signal is best effort, since a device
 * that is offline or not yet known to the inviter's is skipped, so the reads on start
 * and focus are what make sure nothing is missed. Each invitation is announced once
 * per page load; one put off stays on the profile page.
 */
export function useInvitationWatch({ hasProfile, onInvited }: UseInvitationWatchOptions) {
  const announced = new Set<string>();
  let stopWatching: (() => void) | null = null;
  let checking = false;

  async function check(): Promise<void> {
    if (checking || !hasProfile()) return;
    checking = true;
    try {
      const invitations = await runEffect(withService((service) => service.getMyInvitations()));
      for (const view of unannounced(invitations, announced)) {
        announced.add(view.hash.toString());
        onInvited(view);
      }
    } catch {
      // Network hiccup, or no profile yet: the next focus or signal tries again.
    } finally {
      checking = false;
    }
  }

  /** Starts watching; returns the function that stops it. */
  function start(): () => void {
    if (stopWatching) return stop;
    const onFocus = () => check();
    window.addEventListener('focus', onFocus);
    const unsubscribe = holochainClientService.onZomeSignal('administration', (payload) => {
      // The hash is the sender's claim; only the member's own read decides.
      if (isInvitationWaiting(payload)) check();
    });
    stopWatching = () => {
      window.removeEventListener('focus', onFocus);
      unsubscribe();
    };
    check();
    return stop;
  }

  function stop(): void {
    stopWatching?.();
    stopWatching = null;
  }

  return { check, start, stop };
}

/** Accepts one invitation; `true` when it was accepted. */
export async function acceptInvitation(view: InvitationView): Promise<boolean> {
  try {
    await runEffect(withService((service) => service.acceptInvitation(view.hash)));
    return true;
  } catch (err) {
    console.error('Failed to accept invitation:', err);
    return false;
  }
}
