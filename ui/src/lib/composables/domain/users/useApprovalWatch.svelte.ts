import administrationStore from '$lib/stores/administration.store.svelte';
import usersStore from '$lib/stores/users.store.svelte';
import { AdministrationEntity } from '$lib/types/holochain';
import { runEffect } from '$lib/utils/effect';
import holochainClientService from '$lib/services/HolochainClientService.svelte';

/**
 * Watches a pending member's own status so an administrator's decision shows
 * without a reload (#329).
 *
 * The member's status is otherwise read only at start-up and on a few pages. So
 * while the member is pending, it is re-read when the administrator's or steward's
 * node signals that it changed (`update_entity_status` sends a `StatusChanged`
 * remote signal to the member's devices), when the window regains focus, and on a
 * slow poll. The signal is best effort: a device that is offline, or not yet known
 * to the deciding node (likely for someone who joined minutes ago), is skipped
 * without an error, so the poll is the fallback that bounds the wait. Nothing runs
 * for anyone who is not pending.
 */

export const APPROVAL_POLL_MS = 120_000;

/** Whether a signal from the administration zome says the member's status changed. */
export function isStatusChanged(payload: unknown): boolean {
  return (
    typeof payload === 'object' &&
    payload !== null &&
    (payload as { type?: unknown }).type === 'StatusChanged'
  );
}

export type ApprovalChange = 'accepted' | 'left-pending' | null;

/** What a status change means for a member who was pending. */
export function approvalChange(before?: string, after?: string): ApprovalChange {
  if (before !== 'pending' || !after || after === 'pending') return null;
  return after === 'accepted' ? 'accepted' : 'left-pending';
}

/**
 * The dialogs an approval makes out of date: the welcomes that say an administrator
 * will review the profile, shown when it was created (`UserForm`).
 */
export const SUPERSEDED_BY_APPROVAL: readonly string[] = [
  'welcome-and-next-steps',
  'progenitor-welcome'
];

interface ModalQueue<T> {
  close: () => void;
  trigger: (settings: T) => void;
}

/**
 * Shows the approval in front (F12, dogfooding 21 November). The modal store is a queue
 * that shows its first entry only, so an approval triggered while the welcome dialog was
 * still open waited behind it, and the member saw nothing until they closed the welcome.
 * The welcome is out of date once the member is accepted, so it is closed first; any
 * other dialog, one the member may be acting in, stays where it is.
 */
export function showApproval<T extends { meta?: { id?: string } }>(
  store: ModalQueue<T>,
  queue: () => readonly T[],
  approval: T
): void {
  while (SUPERSEDED_BY_APPROVAL.includes(queue()[0]?.meta?.id ?? '')) store.close();
  store.trigger(approval);
}

export interface UseApprovalWatchOptions {
  /** Called once when the member is accepted. */
  onAccepted: () => void;
  /**
   * Called when an administrator asks the still-pending member for more
   * information (a pending status with a new reason, #331), once per request.
   */
  onInformationRequested?: (request: string) => void;
}

/** The request to show, when a pending status now carries one the member hasn't seen. */
export function newInformationRequest(
  seen: string | undefined,
  latestType: string | undefined,
  latestReason: string | undefined
): string | null {
  if (latestType !== 'pending') return null;
  const request = latestReason?.trim();
  if (!request || request === seen?.trim()) return null;
  return request;
}

export function useApprovalWatch({ onAccepted, onInformationRequested }: UseApprovalWatchOptions) {
  let settled = false;
  // The last request announced, so a failed profile refresh can't repeat it every tick.
  let announced: string | undefined;
  let stopWatching: (() => void) | null = null;

  /** Stops the poll and the focus listener. Safe to call more than once. */
  function stop(): void {
    settled = true;
    stopWatching?.();
    stopWatching = null;
  }

  async function check(): Promise<void> {
    if (settled) return;
    // The profile may still be loading at start-up: wait for it.
    if (!usersStore.currentUser?.original_action_hash) return;
    // A profile created in this page load has no status loaded (createUser
    // does not read it back), so load it rather than skip every tick (#329,
    // seen again on 2 November). If that fails, the next tick tries again.
    if (!usersStore.currentUser.status) {
      try {
        await runEffect(usersStore.refreshCurrentUser());
      } catch {
        return;
      }
      if (settled) return;
    }
    const user = usersStore.currentUser;
    if (!user?.original_action_hash || !user.status) return;
    // A member who is not pending never needs watching; nothing in the app returns them to pending.
    if (user.status.status_type !== 'pending') {
      stop();
      return;
    }
    try {
      const latest = await runEffect(
        administrationStore.getLatestStatusForEntity(
          user.original_action_hash,
          AdministrationEntity.Users
        )
      );
      // Another check (a focus during a tick) may have settled the watch while
      // this one was waiting for its answer: then it has nothing left to say.
      if (settled) return;
      const change = approvalChange(user.status?.status_type, latest?.status_type);
      if (change === 'accepted') {
        stop();
        onAccepted();
      } else if (change === 'left-pending') {
        // Rejected or suspended: refresh so the profile guards show the right
        // screen. Stop only once that has worked; if it fails, the next tick
        // finds the member still pending here and tries again.
        await runEffect(usersStore.refreshCurrentUser());
        stop();
      } else {
        // Still pending: has an administrator asked for more information?
        const request = newInformationRequest(
          announced ?? user.status.reason,
          latest?.status_type,
          latest?.reason
        );
        if (request) {
          announced = request;
          // Refresh first so every screen shows the request, then announce it.
          await runEffect(usersStore.refreshCurrentUser()).catch(() => {});
          onInformationRequested?.(request);
        }
      }
    } catch {
      // Network hiccup: the next tick tries again.
    }
  }

  /** Starts watching; returns the function that stops it. */
  function start(): () => void {
    if (settled || stopWatching) return stop;
    const interval = setInterval(check, APPROVAL_POLL_MS);
    const onFocus = () => check();
    window.addEventListener('focus', onFocus);
    // The hash is the sender's claim; the member's own read of their status decides.
    const unsubscribe = holochainClientService.onZomeSignal('administration', (payload) => {
      if (isStatusChanged(payload)) check();
    });
    stopWatching = () => {
      clearInterval(interval);
      window.removeEventListener('focus', onFocus);
      unsubscribe();
    };
    check();
    return stop;
  }

  return {
    check,
    start,
    get watching() {
      return stopWatching !== null;
    }
  };
}
