import { describe, it, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { EXCHANGE_STRINGS } from '$lib/strings/exchanges.strings';

/**
 * Wording and layout from Anita's design review of the exchange screens (December 2026).
 * These pages are mounted elsewhere for their behaviour; this reads the markup for the
 * words, as listing-page-wording.test.ts does.
 */
const markupOf = (path: string) => {
  const source = readFileSync(resolve(process.cwd(), path), 'utf8');
  return source.slice(source.indexOf('</script>'));
};
/** The words as a member reads them, whatever line breaks the formatter puts in. */
const words = (markup: string, from: number, length = 600) =>
  markup.slice(from, from + length).replace(/\s+/g, ' ');

describe('the exchange page', () => {
  const markup = markupOf('src/routes/(public)/exchanges/[id]/+page.svelte');

  it('says who the exchange was with, that it was fulfilled and reviewed, and when', () => {
    const at = markup.indexOf('data-testid="exchange-fulfilled"');
    expect(at).toBeGreaterThan(-1);
    expect(words(markup, at, 200)).toContain(
      "{fill(S.fulfilledReviewed, { name: other?.name ?? 'them', date: doneOn })}"
    );
    expect(EXCHANGE_STRINGS.detail.fulfilledReviewed).toBe(
      'The exchange with {name} has been fulfilled and reviewed ({date}).'
    );
    expect(markup).not.toContain('reviewed by both of you');
  });

  it('tells a reviewer where the review will show and who can read it, before they submit', () => {
    const note = markup.indexOf('data-testid="review-visibility"');
    const submit = markup.indexOf('Submit review');
    expect(note).toBeGreaterThan(-1);
    expect(note).toBeLessThan(submit);
    expect(words(markup, note, 300)).toContain('{S.reviewVisibility}');
    expect(EXCHANGE_STRINGS.detail.reviewVisibility).toBe(
      "Your review shows on this exchange's page, beside theirs. Any member who opens the exchange can read it."
    );
  });
});

describe('the propose page', () => {
  const markup = markupOf('src/routes/(public)/exchanges/propose/+page.svelte');

  it('puts what the proposal is for on the same line as its heading', () => {
    // Inside the heading, as smaller text, so it starts on the heading's line and wraps as
    // a sentence would; a separate block beside it drops below whenever it does not fit.
    const heading = markup.indexOf('<h1 class="h2 leading-snug">');
    const forLine = markup.indexOf('data-testid="proposal-for"');
    const end = markup.indexOf('</h1>', heading);
    expect(words(markup, heading, 80)).toContain(
      '<h1 class="h2 leading-snug"> {S.listing.makeProposal}'
    );
    expect(forLine).toBeGreaterThan(heading);
    expect(forLine).toBeLessThan(end);
    expect(words(markup, forLine, 200)).toContain(
      'for <span class="font-semibold">{listing.title}</span>, with {otherName}'
    );
  });
});
