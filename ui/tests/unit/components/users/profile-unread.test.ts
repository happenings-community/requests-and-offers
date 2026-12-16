import { describe, it, expect, vi, beforeEach } from 'vitest';
import { createRawSnippet, tick } from 'svelte';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { profile } from '../../../mocks/profile-read.svelte';

/**
 * **Create Profile is offered only to someone known to have no profile.** Each place that
 * offers it is mounted with the read failed, then answered "absent", then found.
 */

const { refreshes } = vi.hoisted(() => ({ refreshes: { count: 0 } }));

vi.mock('$lib/stores/users.store.svelte', async () => {
  const { profile } = await import('../../../mocks/profile-read.svelte');
  const { Effect } = await import('effect');
  return {
    default: {
      get currentUser() {
        return profile.currentUser;
      },
      get profileRead() {
        return profile.profileRead;
      },
      get loading() {
        return profile.loading;
      },
      get error() {
        return profile.error;
      },
      acceptedUsers: [],
      getAcceptedUsers: () => Effect.succeed([]),
      refreshCurrentUser: () =>
        Effect.sync(() => {
          refreshes.count += 1;
          return null;
        })
    }
  };
});
vi.mock('$lib/stores/administration.store.svelte', () => ({
  default: { agentIsAdministrator: false, allUsers: [], allOrganizations: [] }
}));
vi.mock('$lib/stores/exchanges.store.svelte', async () => {
  const { Effect } = await import('effect');
  return { default: { exchanges: [], refreshMyExchanges: () => Effect.succeed([]) } };
});
vi.mock('$lib/services/messagingPresence.svelte', () => ({ default: { isAbsent: true } }));
vi.mock('$lib/utils/holochain-client.utils', () => ({ isHolochainConnected: () => true }));
vi.mock('$lib/services/devFeatures.service', () => ({ isTestModeUserListEnabled: () => false }));
vi.mock('@skeletonlabs/skeleton', async () => ({
  getModalStore: () => ({ trigger: vi.fn() }),
  getToastStore: () => ({ trigger: vi.fn() }),
  getDrawerStore: () => ({ open: vi.fn(), close: vi.fn() }),
  popup: () => ({ destroy: vi.fn() }),
  ConicGradient: (await import('../../../mocks/Empty.svelte')).default
}));
const empty = vi.hoisted(() => async () => ({
  default: (await import('../../../mocks/Empty.svelte')).default
}));
vi.mock('$lib/components/network/NetworkStatusPopup.svelte', empty);
vi.mock('$lib/components/users/UserProfile.svelte', empty);
vi.mock('$lib/components/users/UsersTable.svelte', empty);
vi.mock('$lib/components/users/UserForm.svelte', async () => ({
  default: (await import('../../../mocks/UserFormStub.svelte')).default
}));

import NavBar from '$lib/components/shared/NavBar.svelte';
import MenuDrawer from '$lib/components/shared/drawers/MenuDrawer.svelte';
import ProfileGuard from '$lib/components/common/ProfileGuard.svelte';
import HomePage from '../../../../src/routes/+page.svelte';
import MyProfilePage from '../../../../src/routes/(public)/user/+page.svelte';
import EditPage from '../../../../src/routes/(public)/user/edit/+page.svelte';
import CreatePage from '../../../../src/routes/(public)/user/create/+page.svelte';
import UsersPage from '../../../../src/routes/(public)/users/+page.svelte';

const NOTICE = "Your profile hasn't loaded yet";
// A link in most places, a button where the page uses `NavButton`.
const createProfile = () => screen.queryByText(/Create Profile/);
const notice = () => screen.queryByText(NOTICE);
const member = { name: 'Pat', status: { status_type: 'accepted' } };
const inside = createRawSnippet(() => ({ render: () => '<p>members page</p>' }));
// Past the pages' own start-up waits.
const settle = async () => {
  await new Promise((r) => setTimeout(r, 0));
  await tick();
};

beforeEach(() => {
  cleanup();
  refreshes.count = 0;
  Object.assign(profile, { currentUser: null, profileRead: 'failed', loading: false, error: null });
});

const places: [string, () => unknown, boolean][] = [
  ['the nav bar', () => render(NavBar), false],
  ['the drawer', () => render(MenuDrawer), false],
  ['the home page', () => render(HomePage), true],
  ['My Profile', () => render(MyProfilePage), true],
  ['Edit profile', () => render(EditPage), true],
  ['All Users', () => render(UsersPage), false],
  ['a members page', () => render(ProfileGuard, { children: inside }), true]
];

describe.each(places)('%s', (_name, mount, saysWhy) => {
  it('does not offer Create Profile when the read failed', async () => {
    mount();
    await settle();
    expect(createProfile()).toBeNull();
    expect(!!notice()).toBe(saysWhy);
  });

  it('offers it when there is no profile', async () => {
    profile.profileRead = 'absent';
    mount();
    await settle();
    expect(createProfile()).not.toBeNull();
    expect(notice()).toBeNull();
  });

  it('fills in by itself when a retry is answered', async () => {
    mount();
    await settle();
    Object.assign(profile, { currentUser: member, profileRead: 'found' });
    await settle();
    expect(notice()).toBeNull();
    expect(createProfile()).toBeNull();
  });
});

describe('a members page whose member could not be read', () => {
  it('keeps its content back, as for anyone whose membership is not known', async () => {
    render(ProfileGuard, { children: inside });
    await settle();
    expect(screen.queryByText('members page')).toBeNull();
    Object.assign(profile, { currentUser: member, profileRead: 'found' });
    await settle();
    expect(screen.getByText('members page')).toBeTruthy();
  });

  it('keeps the notice up while a retry is under way or another read has failed', async () => {
    render(ProfileGuard, { children: inside });
    profile.loading = true;
    await settle();
    expect(notice()).not.toBeNull();
    Object.assign(profile, { loading: false, error: 'no answer' });
    await settle();
    expect(notice()).not.toBeNull();
    expect(screen.queryByText('members page')).toBeNull();
  });
});

describe('the create page', () => {
  it('shows the notice instead of the form only while the read is failing', async () => {
    render(CreatePage);
    await settle();
    expect(notice()).not.toBeNull();
    expect(screen.queryByText('profile form')).toBeNull();
    profile.profileRead = 'absent';
    await settle();
    expect(notice()).toBeNull();
    expect(screen.getByText('profile form')).toBeTruthy();
  });
});

describe('the notice', () => {
  it('reads the profile again on Try now', async () => {
    render(EditPage);
    await fireEvent.click(screen.getByRole('button', { name: 'Try now' }));
    await settle();
    expect(refreshes.count).toBe(1);
  });
});
