import { describe, it, expect } from 'vitest';
import { describeInvitation } from '$lib/composables/domain/invitations/useMyInvitations.svelte';
import type { InvitationView } from '$lib/services/zomes/administration.service';

const hash = new Uint8Array(39).fill(1);
const view = (offer: InvitationView['invitation']['offer']): InvitationView => ({
  hash,
  invitation: { invitee: hash, offer, grant: hash },
  inviter: hash,
  at: 0
});

describe('describeInvitation', () => {
  it('says what each offer is', () => {
    expect(describeInvitation(view({ Membership: { organization: hash } }))).toBe(
      'Become a member of an organisation'
    );
    expect(describeInvitation(view({ Role: { role: 'admin', scope: null } }))).toBe(
      'Become an administrator of this network'
    );
    expect(describeInvitation(view({ Role: { role: 'org_coordinator', scope: hash } }))).toBe(
      'Become a coordinator of an organisation'
    );
  });
});

describe('unannounced', () => {
  it('leaves out invitations already announced, in their order', async () => {
    const { unannounced } = await import(
      '$lib/composables/domain/invitations/useMyInvitations.svelte'
    );
    const a = { ...view({ Membership: { organization: hash } }), hash: new Uint8Array(39).fill(2) };
    const b = { ...view({ Membership: { organization: hash } }), hash: new Uint8Array(39).fill(3) };
    expect(unannounced([a, b], new Set([a.hash.toString()]))).toEqual([b]);
    expect(unannounced([a, b], new Set())).toEqual([a, b]);
  });
});

describe('isInvitationWaiting', () => {
  it('knows the invitation signal and nothing else', async () => {
    const { isInvitationWaiting } = await import(
      '$lib/composables/domain/invitations/useMyInvitations.svelte'
    );
    expect(isInvitationWaiting({ type: 'InvitationWaiting', hash: [], from: [] })).toBe(true);
    expect(isInvitationWaiting({ type: 'EntryCreated' })).toBe(false);
    expect(isInvitationWaiting(null)).toBe(false);
  });
});
