import { describe, it, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

/**
 * Wording from Anita's design review of the listing pages (December 2026): who a listing
 * is from leads the page, under its title, and the mediums read as the author's preference.
 * The suite does not mount these pages (see send-a-proposal-gate.test.ts), so this reads
 * the markup.
 */
const markupOf = (path: string) => {
  const source = readFileSync(resolve(process.cwd(), path), 'utf8');
  return source.slice(source.indexOf('</script>'));
};

describe.each([
  ['offer', 'src/routes/(public)/offers/[id]/+page.svelte', 'Offered by'],
  ['request', 'src/routes/(public)/requests/[id]/+page.svelte', 'Requested by']
] as const)('the %s page', (_kind, path, byWords) => {
  const markup = markupOf(path);

  it(`says "${byWords}" with the member's name, right under the title`, () => {
    const title = markup.indexOf('</h1>');
    const by = markup.indexOf(byWords);
    expect(by).toBeGreaterThan(title);
    // Nothing else of the page comes between the title and the by-line.
    expect(markup.slice(title, by)).not.toMatch(/<section|<h3/);
    expect(markup.slice(by, by + 400)).toContain('formatUserName(creator.name)');
  });

  it('names the organisation on the same line when the listing has one', () => {
    const by = markup.indexOf(byWords);
    expect(markup.slice(by, by + 600)).toMatch(/\{#if organization\}, for .*organization\.name/s);
  });

  it("links the organisation's name to its page", () => {
    const by = markup.indexOf(byWords);
    expect(markup.slice(by, by + 600)).toMatch(
      /, for <a[^>]*href=\{paths\.organizationDetail\(organization\.original_action_hash\)\}[^>]*>\{organization\.name\}<\/a/s
    );
  });

  it('heads the mediums "Preferred mediums of exchange"', () => {
    expect(markup).toContain('>Preferred mediums of exchange</h3>');
    expect(markup).not.toContain('>Medium of Exchange</h3>');
  });
});

describe('every way into the proposal form says Create a proposal', () => {
  it('reads it from the one string', async () => {
    const { EXCHANGE_STRINGS } = await import('$lib/strings/exchanges.strings');
    expect(EXCHANGE_STRINGS.listing.makeProposal).toBe('Create a proposal');
  });

  it.each([
    'src/lib/components/exchanges/ListingInterest.svelte',
    'src/lib/components/shared/listings/MyListingCard.svelte'
  ])('%s has no hand-written proposal wording left', (path) => {
    const markup = markupOf(path);
    expect(markup).not.toMatch(/Send a proposal|Make a proposal/);
  });
  it('the proposal page reads its title and heading from the one string', () => {
    const source = readFileSync(
      resolve(process.cwd(), 'src/routes/(public)/exchanges/propose/+page.svelte'),
      'utf8'
    );
    expect(source).toContain('pageTitle(S.listing.makeProposal)');
    expect(source).not.toMatch(/Create a proposal|Make a proposal/);
  });

  it("the conversation's hint names the same button", async () => {
    const { MESSAGING_STRINGS } = await import('$lib/strings/messaging.strings');
    expect(MESSAGING_STRINGS.proposal.hint).toBe(
      "When you've agreed new terms, use Create a proposal below."
    );
  });
});
