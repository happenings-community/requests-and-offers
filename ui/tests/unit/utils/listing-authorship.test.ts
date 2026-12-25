import { describe, it, expect, vi, beforeEach } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { Effect as E } from 'effect';
import type { ActionHash, AgentPubKey, Record } from '@holochain/client';

/**
 * **A listing's creator is its poster, never its last editor (#692).**
 *
 * The list readers return each listing's latest revision. After stewarding step 3 a
 * coordinator or moderator often wrote that revision, and the stores took the creator
 * from its author, so the editor became the "creator" everywhere `.creator` is read:
 * the listing pages, the propose page, and the hREA mirror.
 *
 * **To make these go red:** in `listing-authorship.ts`, take the creator from the
 * record's author for a revision too (drop the `isOriginalRecord` branch), or set
 * `authorPubKey` on a revision.
 */

const { getUserByAgentPubKey } = vi.hoisted(() => ({ getUserByAgentPubKey: vi.fn() }));
vi.mock('$lib/stores/users.store.svelte', () => ({ default: { getUserByAgentPubKey } }));

import {
  changedBySomeoneElse,
  isOriginalRecord,
  listingAuthorship
} from '$lib/utils/listing-authorship';

const key = (n: number) => new Uint8Array(39).fill(n) as AgentPubKey;
const hash = (n: number) => new Uint8Array(39).fill(n) as ActionHash;

const record = (type: 'Create' | 'Update', author: AgentPubKey, at: ActionHash) =>
  ({
    signed_action: {
      hashed: { content: { header: { author }, data: { type } }, hash: at },
      signature: new Uint8Array(64)
    },
    entry: { Present: { entry_type: 'App', entry: new Uint8Array() } }
  }) as unknown as Record;

const poster = key(1);
const coordinator = key(2);
const posterUser = hash(11);

beforeEach(() => {
  getUserByAgentPubKey
    .mockReset()
    .mockImplementation((agent: AgentPubKey) =>
      E.succeed(
        agent[0] === poster[0]
          ? { original_action_hash: posterUser }
          : { original_action_hash: hash(22) }
      )
    );
});

describe('listingAuthorship', () => {
  it("reads an unchanged listing's poster from its own author, with no creator-link read", async () => {
    const creatorFromRoot = vi.fn(() => E.succeed(hash(99)));
    const result = await E.runPromise(
      listingAuthorship(record('Create', poster, hash(5)), creatorFromRoot)
    );

    expect(result.creator).toEqual(posterUser);
    expect(result.authorPubKey).toEqual(poster);
    expect(result.lastChangedBy).toEqual(poster);
    expect(creatorFromRoot).not.toHaveBeenCalled();
  });

  it('keeps the poster as creator when a coordinator wrote the latest revision', async () => {
    const creatorFromRoot = vi.fn(() => E.succeed(posterUser));
    const revision = hash(6);
    const result = await E.runPromise(
      listingAuthorship(record('Update', coordinator, revision), creatorFromRoot)
    );

    expect(result.creator, 'the creator is the poster, from the root').toEqual(posterUser);
    expect(result.lastChangedBy, 'the coordinator is only the last editor').toEqual(coordinator);
    expect(
      result.authorPubKey,
      'no key fallback can mistake the editor for the poster'
    ).toBeUndefined();
    expect(creatorFromRoot).toHaveBeenCalledWith(revision);
    expect(getUserByAgentPubKey).not.toHaveBeenCalled();
  });

  it('leaves the creator unknown, not wrong, when the root read fails', async () => {
    const result = await E.runPromise(
      listingAuthorship(record('Update', coordinator, hash(7)), () => E.fail(new Error('offline')))
    );
    expect(result.creator).toBeUndefined();
    expect(result.lastChangedBy).toEqual(coordinator);
  });

  it('tells an original from a revision', () => {
    expect(isOriginalRecord(record('Create', poster, hash(1)))).toBe(true);
    expect(isOriginalRecord(record('Update', poster, hash(1)))).toBe(false);
  });
});

describe('changedBySomeoneElse (ruling 71)', () => {
  it('is false for a change from any of your own devices', () => {
    expect(changedBySomeoneElse(poster, [key(9), poster])).toBe(false);
  });
  it('is true for a change by someone else', () => {
    expect(changedBySomeoneElse(coordinator, [poster])).toBe(true);
  });
  it('claims nothing when it cannot tell', () => {
    expect(changedBySomeoneElse(undefined, [poster])).toBe(false);
    expect(changedBySomeoneElse(coordinator, [])).toBe(false);
  });
});

describe('My Listings offers Restore only for your own removal (ruling 71)', () => {
  const source = readFileSync(
    resolve(process.cwd(), 'src/lib/components/shared/listings/MyListingCard.svelte'),
    'utf8'
  );
  const markup = source.slice(source.indexOf('</script>'));

  it('puts Restore behind the removed-by-someone-else check', () => {
    const at = markup.indexOf('onclick={restore}');
    expect(at).toBeGreaterThan(0);
    const before = markup.slice(0, at);
    expect(before.lastIndexOf('{#if !removedBySomeoneElse}')).toBeGreaterThan(
      before.lastIndexOf('{/if}')
    );
  });

  it('says who removed it when it was not you', () => {
    expect(markup).toContain('data-testid="removed-by-other"');
  });
});
