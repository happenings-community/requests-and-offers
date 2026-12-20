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
import { HolochainClientServiceLive } from '$lib/services/HolochainClientService.svelte';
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
  if ('Membership' in offer) return 'Become a member of an organisation';
  switch (offer.Role.role) {
    case 'admin':
      return 'Become an administrator of this network';
    case 'steward':
      return 'Become a steward of this network';
    case 'org_coordinator':
      return 'Become a coordinator of an organisation';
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
