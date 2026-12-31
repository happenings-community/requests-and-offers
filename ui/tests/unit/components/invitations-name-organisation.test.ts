import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import type { InvitationView } from '$lib/services/zomes/administration.service';

/**
 * Sacha's review of #697: two invitations from different organisations looked the same,
 * on the profile's list and in the modal. Both now name the organisation.
 */

const hash = (fill: number) => new Uint8Array(39).fill(fill);
const membership = (fill: number, name: string): InvitationView => ({
  hash: hash(fill),
  invitation: {
    invitee: hash(1),
    offer: { Membership: { organization: hash(fill) } },
    grant: hash(1)
  },
  inviter: hash(1),
  at: 0,
  organization_name: name
});
const both = [membership(5, 'Garden Share'), membership(6, 'Tool Library')];
const modal = vi.hoisted(() => ({ view: null as unknown }));

vi.mock('$lib/composables/domain/invitations/useMyInvitations.svelte', async (actual) => ({
  ...(await actual<object>()),
  useMyInvitations: () => ({
    invitations: both,
    loading: false,
    accepting: null,
    load: async () => {},
    accept: async () => true
  })
}));
vi.mock('@skeletonlabs/skeleton', async () => {
  const { writable } = await import('svelte/store');
  return {
    getToastStore: () => ({ trigger: vi.fn() }),
    getModalStore: () => {
      const store = writable([{ meta: { invitation: modal.view }, response: vi.fn() }]);
      return Object.assign(store, { close: vi.fn() });
    }
  };
});

afterEach(cleanup);

describe('invitations name their organisation', () => {
  it('lists two simultaneous invitations from different organisations distinctly', async () => {
    const MyInvitations = (await import('$lib/components/users/MyInvitations.svelte')).default;
    render(MyInvitations);
    expect(screen.getByText('Become a member of Garden Share')).toBeTruthy();
    expect(screen.getByText('Become a member of Tool Library')).toBeTruthy();
  });

  it('names the organisation in the invitation modal', async () => {
    modal.view = both[1];
    const InvitationModal = (await import('$lib/components/users/InvitationModal.svelte')).default;
    render(InvitationModal);
    expect(screen.getByText('Become a member of Tool Library.')).toBeTruthy();
  });
});
