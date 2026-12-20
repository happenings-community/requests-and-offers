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
