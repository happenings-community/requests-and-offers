import { describe, it, expect, vi, afterEach, beforeEach } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import type { UIOrganization, UIUser } from '$lib/types/ui';

// After a member or coordinator is added or removed, the organisation page must show the
// change at once. The page holds `organization` and hands it to the tables and dialogs; the
// fix is that each of them asks the page to fetch it again (`onChanged`) instead of reading
// the copy it already has. Found in the 30 November walk of section 8 (8.5 and 8.8).

const h = vi.hoisted(() => ({
  modal: null as unknown as {
    subscribe: (run: (v: unknown) => void) => () => void;
    set: (v: unknown) => void;
  },
  stub: () => ({ default: () => {} })
}));

vi.mock('@skeletonlabs/skeleton', async () => {
  const { writable: w } = await import('svelte/store');
  h.modal = w<unknown>([]);
  return {
    Avatar: () => {},
    ConicGradient: () => {},
    getModalStore: () => ({
      subscribe: h.modal.subscribe,
      // A confirmation is answered Yes at once.
      trigger: (settings: { response?: (r: boolean) => void }) => settings.response?.(true),
      close: vi.fn(),
      clear: vi.fn()
    }),
    getToastStore: () => ({ trigger: vi.fn() })
  };
});
vi.mock('$lib/components/shared/dialogs/ConfirmModal.svelte', h.stub);
vi.mock('$lib/components/users/UserName.svelte', h.stub);
vi.mock('$lib/utils', () => ({
  getUserPictureUrl: () => '',
  // The add dialog queues its confirmation through this helper: answer Yes at once.
  queueAndReverseModal: (settings: { response?: (r: boolean) => void }) => settings.response?.(true)
}));

const hash = (n: number) => new Uint8Array([132, 41, 36, n]);
const ME = hash(1);
const ANA = hash(2);
const BEA = hash(3);
const CAL = hash(4);
const NAMES = new Map([
  [1, 'Me'],
  [2, 'Ana'],
  [3, 'Bea'],
  [4, 'Cal']
]);
const user = (h: Uint8Array) =>
  ({
    name: NAMES.get(h[3])!,
    nickname: '',
    user_type: 'creator',
    email: `${NAMES.get(h[3])!.toLowerCase()}@example.org`,
    original_action_hash: h
  }) as unknown as UIUser;

vi.mock('$lib/stores/users.store.svelte', async () => {
  const { Effect: E } = await import('effect');
  return {
    default: {
      currentUser: { original_action_hash: new Uint8Array([132, 41, 36, 1]) },
      acceptedUsers: [] as UIUser[],
      getUsersByActionHashes: (hs: Uint8Array[]) =>
        E.sync(() => {
          store.userFetches += 1;
          return hs.map(user);
        }),
      getAcceptedUsers: () => E.succeed([])
    }
  };
});
const store = vi.hoisted(() => ({ removed: 0, added: 0, userFetches: 0 }));
vi.mock('$lib/stores/organizations.store.svelte', async () => {
  const { Effect: E } = await import('effect');
  return {
    default: {
      isOrganizationCoordinator: () => E.succeed(true),
      removeMember: () => E.sync(() => ++store.removed > 0),
      removeCoordinator: () => E.sync(() => ++store.removed > 0),
      addMember: () => E.sync(() => ++store.added > 0),
      addCoordinator: () => E.sync(() => ++store.added > 0),
      getLatestOrganization: () => E.succeed(null),
      // A stale copy, as the store held after a coordinator was added: Ana is not in it.
      // Add Coordinator must not read it.
      currentCoordinators: [new Uint8Array([132, 41, 36, 1])]
    }
  };
});

import usersStore from '$lib/stores/users.store.svelte';
import OrganizationMembersTable from '$lib/components/organizations/OrganizationMembersTable.svelte';
import OrganizationCoordinatorsTable from '$lib/components/organizations/OrganizationCoordinatorsTable.svelte';
import AddOrganizationMemberModal from '$lib/components/organizations/AddOrganizationMemberModal.svelte';
import AddOrganizationCoordinatorModal from '$lib/components/organizations/AddOrganizationCoordinatorModal.svelte';

const org = (members: Uint8Array[], coordinators: Uint8Array[] = [ME]) =>
  ({
    name: 'Garden Club',
    original_action_hash: hash(9),
    members,
    coordinators
  }) as unknown as UIOrganization;

beforeEach(() => {
  store.removed = 0;
  store.added = 0;
  store.userFetches = 0;
});
afterEach(cleanup);

describe('Organisation members and coordinators refresh after a change (walk 8.5, 8.8)', () => {
  it('Remove on the members table asks the page for the organisation again, and the list follows it', async () => {
    const { rerender } = render(OrganizationMembersTable, {
      props: { organization: org([ME, ANA, BEA]), memberOnly: false, onChanged: undefined }
    });
    // The page's refresh: it fetches the organisation and hands the new copy down.
    const onChanged = vi.fn(async () => {
      await rerender({ organization: org([ME, ANA]), memberOnly: false, onChanged });
      return true;
    });
    await rerender({ organization: org([ME, ANA, BEA]), memberOnly: false, onChanged });

    const remove = await screen.findAllByRole('button', { name: 'Remove Bea from organization' });
    const fetchesBefore = store.userFetches;
    await fireEvent.click(remove[0]);

    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1));
    expect(store.removed).toBe(1);
    await waitFor(() => {
      expect(screen.getAllByText('Ana').length).toBeGreaterThan(0);
      expect(screen.queryAllByText('Bea')).toHaveLength(0);
    });
    // The list is loaded once after the removal, from the copy the page handed down.
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(store.userFetches - fetchesBefore).toBe(1);
  });

  it('Remove on the coordinators table asks the page for the organisation again, and the list follows it', async () => {
    const { rerender, container } = render(OrganizationCoordinatorsTable, {
      props: { organization: org([ME, CAL], [ME, CAL]), onChanged: undefined }
    });
    // The page's refresh: it fetches the organisation and hands the new copy down.
    const onChanged = vi.fn(async () => {
      await rerender({ organization: org([ME, CAL], [ME]), onChanged });
      return true;
    });
    await rerender({ organization: org([ME, CAL], [ME, CAL]), onChanged });

    const remove = await screen.findAllByRole('button', { name: /Remove Cal/ });
    const fetchesBefore = store.userFetches;
    await fireEvent.click(remove[0]);

    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1));
    expect(store.removed).toBe(1);
    await waitFor(() => {
      expect(screen.getAllByText('Me').length).toBeGreaterThan(0);
      expect(screen.queryAllByText('Cal')).toHaveLength(0);
    });
    // Loaded once after the removal, from the copy the page handed down; spinner ended.
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(store.userFetches - fetchesBefore).toBe(1);
    expect(container.querySelector('.loading-spinner')).toBeNull();
  });

  it('Add Member asks the page for the organisation again once the member is added', async () => {
    const onChanged = vi.fn(async () => true);
    (usersStore as unknown as { acceptedUsers: UIUser[] }).acceptedUsers = [user(ME), user(BEA)];
    h.modal.set([{ meta: { organization: org([ME]), onChanged } }]);

    render(AddOrganizationMemberModal);
    // Bea is the one accepted member not yet in the organisation.
    // The candidate's button, found by the address it shows.
    await fireEvent.click((await screen.findByText('bea@example.org')).closest('button')!);

    await waitFor(() => expect(store.added).toBe(1));
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1));
  });

  it('Add Coordinator offers the members who are not coordinators of the organisation it is handed, and asks for a refresh after adding', async () => {
    (usersStore as unknown as { acceptedUsers: UIUser[] }).acceptedUsers = [
      user(ME),
      user(ANA),
      user(CAL)
    ];
    const onChanged = vi.fn(async () => true);
    h.modal.set([{ meta: { organization: org([ME, ANA, CAL], [ME, ANA]), onChanged } }]);

    render(AddOrganizationCoordinatorModal);

    expect(await screen.findByText('cal@example.org')).toBeTruthy();
    expect(screen.queryByText('me@example.org')).toBeNull();
    expect(screen.queryByText('ana@example.org')).toBeNull();

    // Adding Cal asks the page for the organisation again.
    await fireEvent.click(screen.getByText('cal@example.org').closest('button')!);
    await waitFor(() => expect(store.added).toBe(1));
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1));
  });
});
