import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, cleanup, screen } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import { Effect as E } from 'effect';

/**
 * Action hashes are `Uint8Array`s. `===` on them is true only for the same object, so a status
 * event that carries another array with the same bytes (every read builds a new one) was taken
 * for another record: ActionBar never refreshed, and the profile page never knew whose profile
 * it was. Both compare the bytes now.
 */

const reads = vi.hoisted(() => ({
  statusCalls: 0,
  currentUser: null as unknown,
  shown: null as unknown
}));

const stub = vi.hoisted(() => async () => ({
  default: (await import('../../mocks/Empty.svelte')).default
}));

vi.mock('@skeletonlabs/skeleton', () => ({
  getModalStore: () => ({
    subscribe: (run: (v: unknown) => void) => (run([]), () => undefined),
    trigger: vi.fn(),
    close: vi.fn()
  }),
  getToastStore: () => ({ trigger: vi.fn() })
}));
vi.mock('$app/state', () => ({
  page: {
    url: { pathname: '/' },
    params: {
      id: 'uAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA'
    }
  }
}));
vi.mock('$lib/components/shared/dialogs/PromptModal.svelte', stub);
vi.mock('$lib/components/shared/dialogs/ConfirmModal.svelte', stub);
vi.mock('$lib/components/shared/status/StatusHistoryModal.svelte', stub);
vi.mock('$lib/components/shared/ErrorDisplay.svelte', stub);
vi.mock('$lib/stores/administration.store.svelte', () => ({
  default: {
    administrators: [{}, {}],
    getLatestStatusForEntity: () => {
      reads.statusCalls++;
      return E.succeed({ status_type: 'accepted' });
    }
  }
}));
vi.mock('$lib/stores/users.store.svelte', () => ({
  default: {
    get currentUser() {
      return reads.currentUser;
    },
    getUserByActionHash: () =>
      E.succeed({ name: 'Ada', original_action_hash: new Uint8Array(39).fill(5) })
  }
}));
vi.mock('$lib/components/users/UserProfile.svelte', async () => ({
  default: (await import('../../mocks/ProfileProbe.svelte')).default
}));

const { storeEventBus } = await import('$lib/stores/storeEvents');
const { default: ActionBar } = await import('$lib/components/shared/ActionBar.svelte');
const { default: UserPage } = await import('../../../src/routes/(public)/users/[id]/+page.svelte');

const hash = (fill: number) => new Uint8Array(39).fill(fill);

const settle = async () => {
  flushSync();
  await tick();
  await new Promise((resolve) => setTimeout(resolve, 0));
};

beforeEach(() => {
  cleanup();
  reads.statusCalls = 0;
  reads.currentUser = null;
  storeEventBus.clearAll();
  vi.spyOn(console, 'log').mockImplementation(() => undefined);
});

describe('ActionBar refreshes its status when the event names its entity by bytes', () => {
  it.each([
    [
      'user',
      { user_type: 'creator', original_action_hash: hash(7) },
      'user:status:updated',
      'user'
    ],
    [
      'organization',
      { name: 'Acme', original_action_hash: hash(7) },
      'organization:status:updated',
      'organization'
    ]
  ] as const)('%s', async (_name, entity, event, key) => {
    render(ActionBar as never, { props: { entity } as never });
    await settle();
    expect(reads.statusCalls).toBe(1);

    // Another array, same bytes.
    storeEventBus.emit(event as never, { [key]: { original_action_hash: hash(7) } } as never);
    await settle();
    expect(reads.statusCalls).toBe(2);

    // Another record.
    storeEventBus.emit(event as never, { [key]: { original_action_hash: hash(8) } } as never);
    await settle();
    expect(reads.statusCalls).toBe(2);
  });
});

describe('ActionBar logs nothing on a status event', () => {
  it('neither the event nor the status reaches the console', async () => {
    const log = vi.spyOn(console, 'log');
    const entity = { user_type: 'creator', original_action_hash: hash(7) };
    render(ActionBar as never, { props: { entity } as never });
    await settle();

    storeEventBus.emit('user:status:updated', {
      user: { original_action_hash: hash(7) }
    } as never);
    await settle();

    expect(reads.statusCalls).toBe(2);
    expect(log).not.toHaveBeenCalled();
  });
});

describe('the profile page knows whose profile it shows', () => {
  it('is the current user when the hash holds the same bytes as the current user, not the same array', async () => {
    reads.currentUser = { original_action_hash: hash(5) };
    render(UserPage as never);
    await settle();
    expect(screen.getByTestId('is-current-user').textContent).toBe('yes');
  });

  it('is not the current user when the bytes differ, or nobody is signed in', async () => {
    reads.currentUser = { original_action_hash: hash(6) };
    render(UserPage as never);
    await settle();
    expect(screen.getByTestId('is-current-user').textContent).toBe('no');

    cleanup();
    reads.currentUser = null;
    render(UserPage as never);
    await settle();
    expect(screen.getByTestId('is-current-user').textContent).toBe('no');
  });
});
