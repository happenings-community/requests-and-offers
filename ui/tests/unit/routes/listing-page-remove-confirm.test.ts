import { describe, it, expect, vi, beforeAll, beforeEach } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { Effect as E } from 'effect';
import { encodeHashToBase64 } from '@holochain/client';

/**
 * **Remove on an offer or request page asks in the app, with a reason** (final alpha 2
 * dogfooding; ruling 51).
 *
 * The pages once asked with the browser's own `confirm()`. They now open the app's prompt,
 * and the removal runs only when it is answered. Nothing is deleted: the listing leaves the
 * public lists and can be restored. The reason is optional for the listing's creator and
 * required from anyone else who may remove it (an administrator here; a coordinator for an
 * organisation's listing), as validation requires. **To make these go red:** call
 * `confirm()` again, wire Remove straight to the store, drop the reason, or let an
 * administrator's early "not the creator" return hide the button again.
 */

const { trigger, me, listing, removeOffer, removeRequest, admin } = vi.hoisted(() => {
  const me = new Uint8Array(39).fill(7);
  return {
    trigger: vi.fn(),
    me,
    listing: {
      title: 'Garden help',
      description: 'Weeding on weekends',
      original_action_hash: new Uint8Array(39).fill(3),
      previous_action_hash: new Uint8Array(39).fill(3),
      creator: me,
      created_at: 0,
      updated_at: 0,
      status: 'Active',
      links: []
    },
    removeOffer: vi.fn(),
    removeRequest: vi.fn(),
    admin: { agentIsAdministrator: false }
  };
});

vi.mock('@skeletonlabs/skeleton', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@skeletonlabs/skeleton')>()),
  getModalStore: () => ({ trigger }),
  getToastStore: () => ({ trigger: vi.fn() })
}));

vi.mock('$app/state', () => ({
  page: {
    params: { id: encodeHashToBase64(new Uint8Array(39).fill(3)) },
    url: new URL('http://localhost/offers/x')
  }
}));

vi.mock('$lib/stores/offers.store.svelte', () => ({
  default: { getOffer: () => E.succeed(listing), removeOffer }
}));
vi.mock('$lib/stores/requests.store.svelte', () => ({
  default: {
    getLatestRequest: () => E.succeed(listing),
    getRequest: () => E.succeed(listing),
    removeRequest
  }
}));
vi.mock('$lib/stores/users.store.svelte', () => ({
  default: {
    currentUser: { name: 'Alice', original_action_hash: me, status: { status_type: 'accepted' } },
    getUserByActionHash: () => E.succeed(null)
  }
}));
vi.mock('$lib/stores/organizations.store.svelte', () => ({
  default: { getOrganizationByActionHash: () => E.succeed(null) }
}));
vi.mock('$lib/composables/connection/useConnectionGuard', () => ({
  useConnectionGuard: () => E.succeed(undefined)
}));
vi.mock('$lib/composables/connection/useAdminStatusGuard.svelte', () => ({
  useAdminStatusGuard: () => admin
}));
vi.mock('$lib/components/exchanges/ListingInterest.svelte', async () => ({
  default: (await import('../../mocks/Empty.svelte')).default
}));
vi.mock('$lib/components/shared/BackButton.svelte', async () => ({
  default: (await import('../../mocks/Empty.svelte')).default
}));

type Page = typeof import('../../../src/routes/(public)/offers/[id]/+page.svelte').default;
const pages: { offer?: Page; request?: Page } = {};

beforeAll(async () => {
  pages.offer = (await import('../../../src/routes/(public)/offers/[id]/+page.svelte')).default;
  pages.request = (await import('../../../src/routes/(public)/requests/[id]/+page.svelte'))
    .default as unknown as Page;
}, 60_000);

const reasonForm = (reason: string) => {
  const data = new FormData();
  data.set('reason', reason);
  return { data };
};

beforeEach(() => {
  cleanup();
  trigger.mockReset();
  listing.creator = me;
  admin.agentIsAdministrator = false;
  removeOffer.mockReset().mockReturnValue(E.succeed(undefined));
  removeRequest.mockReset().mockReturnValue(E.succeed(undefined));
});

const cases = [
  { kind: 'offer' as const, remove: removeOffer },
  { kind: 'request' as const, remove: removeRequest }
];

describe('Remove on a listing page', () => {
  it.each(cases)(
    'asks the creator for an optional reason, never the browser',
    async ({ kind, remove }) => {
      const native = vi.spyOn(window, 'confirm');
      render(pages[kind]!);
      await fireEvent.click(await screen.findByRole('button', { name: 'Remove' }));

      expect(native).not.toHaveBeenCalled();
      expect(trigger).toHaveBeenCalledTimes(1);
      const settings = trigger.mock.calls[0][0];
      expect(settings.type).toBe('component');
      expect(settings.meta.message).toContain(`Remove this ${kind}?`);
      expect(settings.meta.inputs[0]).toMatchObject({ name: 'reason', required: false });
      expect(remove).not.toHaveBeenCalled();

      settings.response(reasonForm('  '));
      await waitFor(() => expect(remove).toHaveBeenCalledTimes(1));
      expect(remove).toHaveBeenCalledWith(listing.original_action_hash, null);
      native.mockRestore();
    }
  );

  it.each(cases)('leaves the $kind alone when the prompt is closed', async ({ kind, remove }) => {
    render(pages[kind]!);
    await fireEvent.click(await screen.findByRole('button', { name: 'Remove' }));
    trigger.mock.calls[0][0].response(undefined);
    await new Promise((r) => setTimeout(r, 20));
    expect(remove).not.toHaveBeenCalled();
  });

  it.each(cases)(
    "offers an administrator Remove on another member's $kind, with a reason required",
    async ({ kind, remove }) => {
      listing.creator = new Uint8Array(39).fill(9);
      admin.agentIsAdministrator = true;
      render(pages[kind]!);
      await fireEvent.click(await screen.findByRole('button', { name: 'Remove' }));

      const settings = trigger.mock.calls[0][0];
      expect(settings.meta.inputs[0]).toMatchObject({ name: 'reason', required: true });
      settings.response(reasonForm('spam'));
      await waitFor(() =>
        expect(remove).toHaveBeenCalledWith(listing.original_action_hash, 'spam')
      );
    }
  );

  it.each(cases)(
    'offers no Remove to a member who neither posted the $kind nor moderates',
    async ({ kind }) => {
      listing.creator = new Uint8Array(39).fill(9);
      render(pages[kind]!);
      await screen.findByText('Garden help');
      expect(screen.queryByRole('button', { name: 'Remove' })).toBeNull();
    }
  );
});
