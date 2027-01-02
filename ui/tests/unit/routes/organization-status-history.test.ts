import { describe, it, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

/**
 * An organisation's status history prints every revision's reason, an information request
 * included, so the organisation page offers it only to the organisation's coordinators and
 * its proposer, as a member's profile offers it only on their own view (#331, #513).
 * The suite does not mount this page (see send-a-proposal-gate.test.ts), so this reads the
 * markup.
 */
const markup = (() => {
  const source = readFileSync(
    resolve(process.cwd(), 'src/routes/(public)/organizations/[id]/+page.svelte'),
    'utf8'
  );
  return source.slice(source.indexOf('</script>'));
})();

describe('the organisation page', () => {
  it('offers the status history only to its coordinators and proposer', () => {
    const button = markup.indexOf('onclick={handleStatusHistoryModal}');
    expect(button).toBeGreaterThan(-1);
    const guard = markup.lastIndexOf('{#if agentIsCoordinator || agentIsProposer}', button);
    expect(guard).toBeGreaterThan(-1);
    // No block closes between the guard and the button, so the guard wraps it.
    expect(markup.slice(guard, button)).not.toContain('{/if}');
  });

  it('opens the history from that one button only', () => {
    expect(markup.match(/handleStatusHistoryModal/g)).toHaveLength(1);
  });
});
