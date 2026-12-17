import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, cleanup } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import { Effect as E } from 'effect';
import { storeEventBus } from '$lib/stores/storeEvents';

/**
 * The two status-history pages fetch their history in the background and refetch when a status
 * changes. The fetch is a fiber the page owns: leaving the page interrupts it, so a late
 * response cannot write into a page that is gone (#134's class), and a refetch replaces one
 * still in flight instead of racing it.
 *
 * Before, the fetch was forked with `E.runFork`, which nothing could interrupt.
 */

/** One entry per started fetch, in order: `interrupted` flips when its fiber is interrupted. */
const started: Array<{ name: string; interrupted: boolean }> = [];

/** A fetch that never finishes, so the test decides when the page goes away. */
const pendingFetch = (name: string) => {
  const record = { name, interrupted: false };
  started.push(record);
  return E.never.pipe(
    E.onInterrupt(() =>
      E.sync(() => {
        record.interrupted = true;
      })
    )
  );
};

/** When true, the next organizations fetch completes at once instead of hanging. */
let organizationsFetchCompletes = false;
/** How the next fetches end, taken in order; when empty, a fetch hangs (`pendingFetch`). */
const nextUsers: Array<'done' | 'fail'> = [];
const nextOrganizations: Array<'done' | 'fail'> = [];

const scripted = (queue: Array<'done' | 'fail'>, name: string) => {
  const next = queue.shift();
  if (next === 'done') return E.void;
  if (next === 'fail') return E.fail(new Error('no answer yet'));
  return pendingFetch(name);
};

vi.mock('$lib/stores/administration.store.svelte', () => ({
  default: {
    allUsersStatusesHistory: [],
    allOrganizationsStatusesHistory: [],
    fetchAllUsersStatusHistory: () => scripted(nextUsers, 'users'),
    fetchAllOrganizationsStatusHistory: () =>
      organizationsFetchCompletes ? E.void : scripted(nextOrganizations, 'organizations')
  }
}));
vi.mock('$lib/components/shared/status/StatusTable.svelte', async () => ({
  default: (await import('../../mocks/Empty.svelte')).default
}));

const { default: UsersHistoryPage } = await import(
  '../../../src/routes/admin/users/status-history/+page.svelte'
);
const { default: OrganizationsHistoryPage } = await import(
  '../../../src/routes/admin/organizations/status-history/+page.svelte'
);

const settle = async () => {
  flushSync();
  await tick();
  await new Promise((resolve) => setTimeout(resolve, 0));
};

beforeEach(() => {
  cleanup();
  started.length = 0;
  organizationsFetchCompletes = false;
  nextUsers.length = 0;
  nextOrganizations.length = 0;
  storeEventBus.clearAll();
  vi.spyOn(console, 'log').mockImplementation(() => undefined);
});

describe('the users status-history page', () => {
  it('starts its fetch on mount and interrupts it when the page goes away', async () => {
    const { unmount } = render(UsersHistoryPage);
    await settle();
    expect(started).toEqual([{ name: 'users', interrupted: false }]);

    unmount();
    await settle();
    expect(started[0].interrupted).toBe(true);
  });

  it('a status change refetches, and the refetch replaces the one in flight', async () => {
    render(UsersHistoryPage);
    await settle();

    storeEventBus.emit('user:status:updated', { user: {} as never });
    await settle();

    expect(started.map((s) => s.name)).toEqual(['users', 'users']);
    expect(started[0].interrupted).toBe(true);
    expect(started[1].interrupted).toBe(false);
  });

  it('keeps the users and organizations fetches in separate tasks, so one never interrupts the other', async () => {
    render(UsersHistoryPage);
    await settle();

    storeEventBus.emit('organization:status:updated', { organization: {} as never });
    await settle();

    expect(started.map((s) => s.name)).toEqual(['users', 'organizations']);
    // A different history is a different task: the users fetch stays in flight.
    expect(started[0].interrupted).toBe(false);
  });

  it('interrupts both fetches when the page goes away', async () => {
    const { unmount } = render(UsersHistoryPage);
    await settle();
    storeEventBus.emit('organization:status:updated', { organization: {} as never });
    await settle();

    unmount();
    await settle();
    expect(started.every((s) => s.interrupted)).toBe(true);
  });
});

describe('the organizations status-history page', () => {
  it('starts its fetch on mount and interrupts it when the page goes away', async () => {
    const { unmount } = render(OrganizationsHistoryPage);
    await settle();
    expect(started).toEqual([{ name: 'organizations', interrupted: false }]);

    unmount();
    await settle();
    expect(started[0].interrupted).toBe(true);
  });

  it('a status change refetches, and the refetch replaces the one in flight', async () => {
    render(OrganizationsHistoryPage);
    await settle();

    storeEventBus.emit('organization:status:updated', { organization: {} as never });
    await settle();

    expect(started.map((s) => s.name)).toEqual(['organizations', 'organizations']);
    expect(started[0].interrupted).toBe(true);
    expect(started[1].interrupted).toBe(false);
  });
});

describe('the organizations page loading indicator follows the fetch', () => {
  it('shows the spinner while the first fetch is still running', async () => {
    const { queryByText } = render(OrganizationsHistoryPage);
    await settle();
    expect(queryByText('Loading status history...')).not.toBeNull();
  });

  it('hides the spinner once the first fetch has finished', async () => {
    organizationsFetchCompletes = true;
    const { queryByText } = render(OrganizationsHistoryPage);
    await settle();
    expect(queryByText('Loading status history...')).toBeNull();
  });
});

describe('the users status-history page writes nothing to the console', () => {
  it('logs nothing on mount, on a status change, or on leaving', async () => {
    const log = vi.mocked(console.log);
    log.mockClear();
    const { unmount } = render(UsersHistoryPage);
    await settle();
    storeEventBus.emit('user:status:updated', { user: {} as never });
    storeEventBus.emit('organization:status:updated', { organization: {} as never });
    await settle();
    unmount();
    await settle();
    expect(log).not.toHaveBeenCalled();
  });
});

describe('a failed fetch says so, instead of an empty table that reads as no history', () => {
  it.each([
    ['organizations', () => nextOrganizations, () => OrganizationsHistoryPage],
    ['users', () => nextUsers, () => UsersHistoryPage]
  ] as const)('on the %s page, with a way to try again', async (_kind, queue, page) => {
    queue().push('fail', 'done');
    const { queryByTestId, getByRole, queryByText } = render(page());
    await settle();
    expect(queryByText('Loading status history...')).toBeNull();
    expect(queryByTestId('history-failed')).not.toBeNull();

    getByRole('button', { name: 'Try again' }).click();
    await settle();
    expect(queryByTestId('history-failed')).toBeNull();
  });
});

describe('the users page loading indicator follows the fetch', () => {
  it('shows the spinner while the first fetch is still running', async () => {
    const { queryByText } = render(UsersHistoryPage);
    await settle();
    expect(queryByText('Loading status history...')).not.toBeNull();
  });

  it('hides the spinner once the first fetch has finished', async () => {
    nextUsers.push('done');
    const { queryByText } = render(UsersHistoryPage);
    await settle();
    expect(queryByText('Loading status history...')).toBeNull();
  });
});

describe('a refetch keeps the table on screen', () => {
  it.each([
    [
      'organizations',
      () => nextOrganizations,
      () => OrganizationsHistoryPage,
      'organization:status:updated'
    ],
    ['users', () => nextUsers, () => UsersHistoryPage, 'user:status:updated']
  ] as const)(
    'on the %s page, while the next fetch is pending',
    async (kind, queue, page, event) => {
      queue().push('done');
      const { queryByText, queryByTestId } = render(page());
      await settle();
      expect(queryByText('Loading status history...')).toBeNull();

      // The next fetch hangs: the page must not blank the table while it runs.
      storeEventBus.emit(event, {} as never);
      await settle();
      expect(started.some((s) => s.name === kind && !s.interrupted)).toBe(true);
      expect(queryByText('Loading status history...')).toBeNull();
      expect(queryByTestId('history-failed')).toBeNull();
    }
  );
});
