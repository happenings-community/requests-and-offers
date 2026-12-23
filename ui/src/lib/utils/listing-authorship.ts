import type { ActionHash, AgentPubKey, Record } from '@holochain/client';
import { Effect as E, pipe } from 'effect';
import usersStore from '$lib/stores/users.store.svelte';

/**
 * Who posted a listing, and who last changed it (#692).
 *
 * The list readers return each listing's latest revision. Its author is whoever
 * last changed the listing: the poster, or since stewarding step 3 a coordinator or
 * moderator. Taking the creator from that author named the last editor as creator.
 *
 * - An original record (never changed): its author is the poster. Their profile is
 *   read as before, so an unchanged listing costs no extra read.
 * - A revision: the creator comes from the creator link on the chain root
 *   (`get_offer_creator` / `get_request_creator` resolve to the root). The revision's
 *   author is kept only as `lastChangedBy`, and `authorPubKey` is left unset so the
 *   key-based ownership fallbacks never mistake an editor for the poster.
 */
export type ListingAuthorship = {
  creator?: ActionHash;
  authorPubKey?: AgentPubKey;
  lastChangedBy: AgentPubKey;
};

/** A record is a listing's original when its action is a Create, not an Update.
 * (@holochain/client 0.21's ActionData union omits Create and Update, although the
 * 0.7 conductor sends both, hence the read through `type`.) */
export const isOriginalRecord = (record: Record): boolean =>
  (record.signed_action.hashed.content.data as { type?: string }).type === 'Create';

export function listingAuthorship(
  record: Record,
  creatorFromRoot: (hash: ActionHash) => E.Effect<ActionHash | null, unknown>
): E.Effect<ListingAuthorship, never> {
  const author = record.signed_action.hashed.content.header.author;
  if (isOriginalRecord(record)) {
    return pipe(
      usersStore.getUserByAgentPubKey(author),
      E.catchAll(() => E.succeed(null)),
      E.map((profile) => ({
        creator: profile?.original_action_hash,
        authorPubKey: author,
        lastChangedBy: author
      }))
    );
  }
  return pipe(
    creatorFromRoot(record.signed_action.hashed.hash),
    E.catchAll(() => E.succeed(null)),
    E.map((creator) => ({ creator: creator ?? undefined, lastChangedBy: author }))
  );
}

/**
 * Whether a listing's latest change was made by someone other than the current
 * person, on any of their devices (for a removed listing: removed by someone else).
 */
export function changedBySomeoneElse(
  lastChangedBy: AgentPubKey | undefined,
  myAgents: AgentPubKey[]
): boolean {
  if (!lastChangedBy || myAgents.length === 0) return false;
  const last = lastChangedBy.toString();
  return !myAgents.some((agent) => agent.toString() === last);
}
