import { describe, it, expect } from 'vitest';
import { graceEndsAt, retirementNotice, RETIREMENT_GRACE_DAYS } from '$lib/utils/retirement';

/**
 * **A retired item spreads to its listings** (Sam, 31 December): the author is told what
 * was retired, that the listing takes no new proposals, how to go on, and how long they
 * have. **To make these go red:** change the grace period, or tell an author whose
 * listing names nothing retired.
 */
describe('retirement', () => {
  it('ends the grace period 14 days after the retirement', () => {
    expect(RETIREMENT_GRACE_DAYS).toBe(14);
    const retired = Date.UTC(2027, 0, 1) * 1000;
    expect(graceEndsAt(retired).toISOString()).toBe('2027-01-15T00:00:00.000Z');
  });

  it('says nothing when nothing the listing names is retired', () => {
    expect(retirementNotice(false, 0)).toBeNull();
  });

  it.each([
    [true, 0, 'Its service type has been retired, so it takes no new proposals'],
    [
      false,
      1,
      'A medium of exchange it names has been retired, so no new proposal can be settled in them'
    ],
    [false, 2, 'Mediums of exchange it names have been retired'],
    [true, 1, 'Its service type and a medium of exchange it names have been retired']
  ])('names what was retired (service type %s, %i mediums)', (serviceType, mediums, opening) => {
    const notice = retirementNotice(serviceType, mediums)!;
    expect(notice.startsWith(opening)).toBe(true);
    expect(notice).toContain('archive it, and post a new listing if you still want to');
    expect(notice).toContain('After 14 days an administrator may remove it');
  });
});
