import type { UIOrganization } from '$lib/types/ui';

/**
 * Whether its creator may withdraw an organisation (ruling 32): a proposal that has
 * never been approved and has no coordinator. An approved organisation is never
 * deleted, even one whose last coordinator has since been removed, so its status
 * decides, not only who coordinates it now. An organisation whose status this device
 * has not read yet is not offered: the creator can try again once it has.
 */
export function isWithdrawableProposal(
  organization: Pick<UIOrganization, 'coordinators' | 'status'>
): boolean {
  const status = organization.status?.status_type;
  return organization.coordinators.length === 0 && (status === 'pending' || status === 'rejected');
}
