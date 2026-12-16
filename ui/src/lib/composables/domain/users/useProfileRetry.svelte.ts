import usersStore from '$lib/stores/users.store.svelte';
import { runEffect } from '$lib/utils/effect';

/**
 * Reads the member's own profile again after a read that was not answered.
 *
 * A conductor that has just restarted can wait out a read's whole 60 seconds with no peer
 * answering, and the profile was read once, at start-up: one unlucky read left the member
 * without their profile until they reloaded. While the read stands as `failed` it is tried
 * again on a short poll, when the window regains focus, and when the network comes back.
 * Nothing runs once the read is answered, whether or not there is a profile.
 */

export const PROFILE_RETRY_MS = 15_000;

/**
 * Reads the profile once more; a failure is left standing in `profileRead`. The store lets one
 * refresh run at a time, so asking during a slow read adds nothing.
 */
export async function readProfileAgain(): Promise<void> {
  await runEffect(usersStore.refreshCurrentUser()).catch(() => {});
}

export function useProfileRetry() {
  async function check(): Promise<void> {
    if (usersStore.profileRead !== 'failed') return;
    await readProfileAgain();
  }

  /** Starts retrying; returns the function that stops it. */
  function start(): () => void {
    const interval = setInterval(check, PROFILE_RETRY_MS);
    window.addEventListener('focus', check);
    window.addEventListener('online', check);
    return () => {
      clearInterval(interval);
      window.removeEventListener('focus', check);
      window.removeEventListener('online', check);
    };
  }

  return { check, start };
}
