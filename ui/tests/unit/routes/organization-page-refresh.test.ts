import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { encodeHashToBase64 } from '@holochain/client';
import type { UIOrganization, UIUser } from '$lib/types/ui';

/**
 * The organisation page shows a removed member gone at once, and makes the fetched
 * organisation the store's current one, which Add Coordinator offers its candidates from.
 *
 * Found in the alpha 2 walk (section 8, steps 8.5 and 8.8): the page loaded the organisation
 * once, so its members list kept the old members until the page was opened again.
 */

const h = vi.hoisted(() => {
  const hash = (n: number) => {
    const b = new Uint8Array(39);
    b.set([132, 41, 36]);
    b[3] = n;
    return b;
  };
  const ME = hash(1);
  const ANA = hash(2);
  const BEA = hash(3);
  const ORG = hash(9);
  const org = (members: Uint8Array[]) =>
    ({
      name: 'Garden Club',
      description: '',
      full_legal_name: 'Garden Club',
      email: 'g@example.org',
      location: 'Colchester',
      urls: [],
      original_action_hash: ORG,
      previous_action_hash: ORG,
      members,
      coordinators: [ME],
      status: { status_type: 'accepted' }
    }) as unknown;
  return {
    hash,
    ME,
    ANA,
    BEA,
    ORG,
    org,
    // What the zome returns, call by call; the test sets it.
    fetches: [] as Array<unknown | Error>,
    setCurrent: [] as unknown[],
    toasts: [] as Array<{ message: string; background?: string }>,
    // Dialogs the page opens (Add Member, Add Coordinator), with the meta it hands them.
    dialogs: [] as Array<{ meta?: { onChanged?: () => Promise<void> } }>,
    names: new Map([
      [1, 'Me'],
      [2, 'Ana'],
      [3, 'Bea'],
      [4, 'Cal']
    ])
  };
});

vi.mock('$app/state', () => ({
  page: {
    url: new URL('http://localhost/organizations/x'),
    params: { id: encodeHashToBase64(h.ORG) }
  }
}));

vi.mock('@skeletonlabs/skeleton', async () => ({
  Avatar: (await import('../../mocks/Empty.svelte')).default,
  Tab: (await import('../../mocks/Empty.svelte')).default,
  TabGroup: (await import('../../mocks/TabGroupPanel.svelte')).default,
  getModalStore: () => ({
    subscribe: (run: (v: unknown) => void) => (run([]), () => {}),
    // A confirmation (it has a response) is answered Yes at once; any other dialog is kept
    // for the test to act as.
    trigger: (settings: {
      meta?: { onChanged?: () => Promise<void> };
      response?: (r: boolean) => void;
    }) => (settings.response ? settings.response(true) : h.dialogs.push(settings)),
    close: vi.fn(),
    clear: vi.fn()
  }),
  getToastStore: () => ({
    trigger: (t: { message: string; background?: string }) => h.toasts.push(t)
  })
}));
for (const path of [
  '$lib/components/shared/dialogs/ConfirmModal.svelte',
  '$lib/components/shared/status/StatusHistoryModal.svelte',
  '$lib/components/organizations/AddOrganizationMemberModal.svelte',
  '$lib/components/organizations/AddOrganizationCoordinatorModal.svelte',
  '$lib/components/organizations/OrganizationCoordinatorsTable.svelte',
  '$lib/components/requests/RequestsTable.svelte',
  '$lib/components/offers/OffersTable.svelte',
  '$lib/components/shared/MarkdownRenderer.svelte',
  '$lib/components/shared/ExternalLink.svelte',
  '$lib/components/users/UserName.svelte'
]) {
  vi.doMock(path, async () => ({ default: (await import('../../mocks/Empty.svelte')).default }));
}

vi.mock('$lib/stores/organizations.store.svelte', async () => {
  const { Effect: E } = await import('effect');
  return {
    default: {
      getLatestOrganization: () =>
        E.suspend(() => {
          const next = h.fetches.shift();
          return next instanceof Error ? E.fail(next) : E.succeed(next ?? null);
        }),
      setCurrentOrganization: (o: unknown) => E.sync(() => void h.setCurrent.push(o)),
      isOrganizationCoordinator: () => E.succeed(true),
      getUserOrganizations: () => E.succeed([]),
      leaveOrganization: () => E.succeed(true),
      removeMember: () => E.succeed(true)
    }
  };
});
vi.mock('$lib/stores/users.store.svelte', async () => {
  const { Effect: E } = await import('effect');
  const user = (x: Uint8Array) =>
    ({
      name: h.names.get(x[3]),
      nickname: '',
      user_type: 'creator',
      email: '',
      original_action_hash: x
    }) as unknown as UIUser;
  return {
    default: {
      currentUser: { name: 'Me', original_action_hash: h.ME, status: { status_type: 'accepted' } },
      refreshCurrentUser: () => E.succeed(null),
      getUserByActionHash: (x: Uint8Array) => E.succeed(user(x)),
      getUsersByActionHashes: (xs: Uint8Array[]) => E.succeed(xs.map(user))
    }
  };
});
vi.mock('$lib/stores/administration.store.svelte', async () => {
  const { Effect: E } = await import('effect');
  return { default: { getEntityStatusHistory: () => E.succeed([]) } };
});
vi.mock('$lib/stores/requests.store.svelte', async () => {
  const { Effect: E } = await import('effect');
  return { default: { getOrganizationRequests: () => E.succeed([]) } };
});
vi.mock('$lib/stores/offers.store.svelte', async () => {
  const { Effect: E } = await import('effect');
  return { default: { getOrganizationOffers: () => E.succeed([]) } };
});

const { default: OrganizationPage } = await import(
  '../../../src/routes/(public)/organizations/[id]/+page.svelte'
);

beforeEach(() => {
  h.fetches.length = 0;
  h.setCurrent.length = 0;
  h.toasts.length = 0;
  h.dialogs.length = 0;
});
afterEach(cleanup);

const removeBea = async () => {
  const buttons = await screen.findAllByRole('button', { name: 'Remove Bea from organization' });
  await fireEvent.click(buttons[0]);
};

describe('Organisation page: a removed member is gone at once (walk 8.8)', () => {
  it('fetches the organisation again, draws it, and makes it the current one', async () => {
    const before = h.org([h.ME, h.ANA, h.BEA]);
    const after = h.org([h.ME, h.ANA]);
    h.fetches.push(before, after);

    render(OrganizationPage);
    await screen.findAllByText('Bea');
    await removeBea();

    // The list is drawn again: Ana still there, Bea gone (not merely a spinner in between).
    await waitFor(() => {
      expect(screen.getAllByText('Ana').length).toBeGreaterThan(0);
      expect(screen.queryAllByText('Bea')).toHaveLength(0);
    });
    // Add Coordinator reads its candidates from the store's current organisation.
    expect(h.setCurrent.at(-1)).toBe(after as UIOrganization);
    expect(h.toasts.map((t) => t.message)).toContain('Member removed successfully');
  });

  it('says so when the organisation cannot be fetched again', async () => {
    h.fetches.push(h.org([h.ME, h.ANA, h.BEA]), new Error('No network'));

    render(OrganizationPage);
    await screen.findAllByText('Bea');
    await removeBea();

    await waitFor(() =>
      expect(h.toasts).toContainEqual({
        message:
          "Saved, but the list couldn't be refreshed. Open the organisation again to see it.",
        background: 'variant-filled-warning'
      })
    );
  });
});

describe('Organisation page: an added member shows at once (walk 8.5)', () => {
  it('hands Add Member the refresh, which draws the organisation with the new member', async () => {
    const CAL = h.hash(4);
    h.fetches.push(h.org([h.ME, h.ANA]), h.org([h.ME, h.ANA, CAL]));

    render(OrganizationPage);
    await screen.findAllByText('Ana');
    await fireEvent.click(await screen.findByRole('button', { name: 'Add Member' }));

    // The dialog itself is tested on its own; here the page must hand it the refresh.
    const onChanged = h.dialogs.at(-1)?.meta?.onChanged;
    expect(onChanged).toBeTypeOf('function');
    await onChanged!();

    await waitFor(() => expect(screen.getAllByText('Cal').length).toBeGreaterThan(0));
  });
});
