import { describe, expect, it } from 'vitest';
import { isWithdrawableProposal } from '$lib/utils/organization-proposal';
import type { UIOrganization } from '$lib/types/ui';

type Org = Pick<UIOrganization, 'coordinators' | 'status'>;
const org = (status: string | undefined, coordinators = 0): Org =>
  ({
    coordinators: Array(coordinators).fill(new Uint8Array(39)),
    status: status ? { status_type: status } : undefined
  }) as unknown as Org;

describe('isWithdrawableProposal', () => {
  it('offers withdrawal for a pending or rejected proposal with no coordinator', () => {
    expect(isWithdrawableProposal(org('pending'))).toBe(true);
    expect(isWithdrawableProposal(org('rejected'))).toBe(true);
  });

  it('never for an approved organisation, even one whose last coordinator was removed', () => {
    expect(isWithdrawableProposal(org('accepted'))).toBe(false);
    expect(isWithdrawableProposal(org('suspended indefinitely'))).toBe(false);
  });

  it('never while it has a coordinator, or before its status is read', () => {
    expect(isWithdrawableProposal(org('pending', 1))).toBe(false);
    expect(isWithdrawableProposal(org(undefined))).toBe(false);
  });
});
