# Pagination: how collection reads page

Design note, 2026-11-30, revised 2026-12-24, for #631.
Status: proposed, for beta 1 (a public beta aiming at 500 members, 5 000 listings, and 100 members joining within one hour).
It settles the read signature every collection read takes, where each collection's pages come from, how a page keeps its order, how a list catches up, and what the interface asks for.
It writes no code: #637, #638 and #640 build it, and requests-offers-design-system#107 draws its states.

File references are to `dev` at `aca22995`.
Coordinator paths are relative to `dnas/requests_and_offers/zomes/coordinator/`, and interface paths to `ui/src/`.
Open PRs were read at these commits: #687 (`9e33e45b`), #688 (`bb5d0994`), #689 (`2de36209`), #690 (`a43b429a`).
Holochain references are to the 0.7.0 crates `dev` uses.
Every passage cited is the same in 0.7.1 and 0.7.2, though some line numbers move; #639 moves the app to 0.7.2, and 0.7.3 may follow.

## Words

- **Index link.** A link from an anchor to an item, whose only job is to list it.
- **Anchor.** A `Path` hash used as a link base. No entry is written for it (`hdk-0.7.0/src/hash_path/path.rs:107-114`).
- **Bucket.** An anchor that holds the index links of one week.
- **Key.** What orders an index link: its bucket's week, its timestamp, its `create_link_hash`.
- **Cursor.** The key of the last index link a read examined.
- **Resolving.** Turning an index link into what the list shows: the latest revision of its target.

## What exists on `dev`

Every collection read is one `get_links` on one anchor, then a resolve of every link it returned.
None takes a limit or a cursor.

| Read | Anchor | Code | Resolving |
|---|---|---|---|
| `get_active_requests`, `get_active_offers` | `requests.active`, `offers.active` | `requests/src/request.rs:201-215`, `offers/src/offer.rs:200-216` | per link, a `get_links` for the updates, then one batched `get` (`request.rs:141-183`) |
| `get_archived_requests`, `get_archived_offers` | `requests.archived`, `offers.archived` | `request.rs:217-229`, `offer.rs:224` | the same |
| `get_accepted_entities` | `{entity}.status.accepted` | `administration/src/status.rs:256-268` | links only; the interface makes two calls per member, one member at a time (`lib/stores/users.store.svelte.ts:536-556`) |
| `get_all_users`, `get_all_organizations_links` | `users`, `organizations` | `users_organizations/src/administration.rs:7-55` | links only |
| the three service type status reads | `service_types.status.*` | `service_types/src/service_type.rs:261-314` | per link, a `get_links` and a `get` |
| `get_requests_for_service_type`, `get_offers_for_service_type` | the service type | `service_type.rs:669-697` | since #674, each active listing once, as its latest revision (`request.rs:738-772`, `offer.rs:744-778`) |

What stands in the way:

- **An edit moves the listing's index link.** `update_request` deletes it and writes a new one (`request.rs:396-426`), and `update_offer` does the same (`offer.rs:402-432`).
- **Any status change rewrites the accepted link,** even from accepted to accepted (`status.rs:435-446`).
- **The main lists have no order of their own.** `/requests`, `/offers`, `/users`, `/organizations` and their admin twins render in arrival order, which is #610. Other screens do sort: exchanges, the hREA dashboard, conversations, status history, My listings, and an organisation's member tables.
- **The paging helpers do not fit.** `createPaginatedFetcher` takes an offset and returns a total (`lib/utils/store-helpers/fetching-helpers.ts:257-289`). Nothing calls it, and nothing reads `PAGINATION` (`lib/utils/constants.ts:39-46`).

## What Holochain 0.7 gives a paging read

- **`LinkQuery` filters, it does not limit** (`holochain_zome_types-0.7.0/src/query.rs:81-99`). `before` and `after` are inclusive, on the link's own timestamp (`holochain_state-0.7.0/src/dht_store/reads.rs:1154-1192`).
- **Links come back oldest first** (`reads.rs:1205`, `:1301`), with no order between equal timestamps.
- **An authority reads every create on the base, then filters,** and returns every `DeleteLink` (`holochain_cascade-0.7.0/src/authority.rs:145-154`, `:260-298`). A `before` cursor on one anchor still carries every older link.
- **An authority for a base reads it from its own store,** even with `GetStrategy::Network` (`holochain_cascade-0.7.0/src/lib.rs:507-526`).
- **A synced node is an authority for everything.** An agent joins with a full target arc (`holochain_p2p-0.7.0/src/spawn/actor.rs:1702-1707`). The conductor's arc factor defaults to 1 (`holochain_conductor_api-0.7.0/src/config/conductor.rs:356-359`, `:413`), and anything higher is brought back to 1 "until sharding is implemented" (`holochain_p2p-0.7.0/src/local_agent.rs:131-140`). Its stored arc starts empty (`local_agent.rs:70`) and goes to full in one step once synced (`kitsune2_gossip-0.5.2/src/storage_arc.rs:99-105`), so until then a new member reads from the network. A node set to factor 0 always does.
- **`get` and `get_links` take a list,** ten in flight at a time, and keep its order (`holochain-0.7.0/src/core/ribosome/host_fn/get.rs:37`, `holochain-0.7.0/src/core/ribosome/host_fn/get_links.rs:63`).
- **`count_links` is a separate read,** which goes to the network when the node is not an authority (`holochain_cascade-0.7.0/src/lib.rs:582-590`).
- **Timestamps are the author's.** System validation only refuses an action dated before the previous one on its chain (`holochain-0.7.0/src/core/sys_validate.rs:246-256`).

## Decisions

### 1. One read signature

```rust
pub struct PageInput {
  /// How many items, clamped to 1..=100. Default 20.
  pub limit: u16,
  /// The `next` of the previous page; `None` for the first.
  pub before: Option<PageKey>,
  /// Only items whose index link is dated at or after this: a refresh (decision 5).
  pub since: Option<Timestamp>,
}

/// Compared field by field, newest first.
pub struct PageKey {
  /// The bucket's week; 0 for a list on a single anchor.
  pub week: u32,
  pub timestamp: Timestamp,
  pub create_link_hash: ActionHash,
}

pub struct PageItem<T> {
  pub key: PageKey,
  pub original_action_hash: ActionHash,
  pub item: T,
}

pub struct Page<T> {
  pub items: Vec<PageItem<T>>,
  /// Where the next page starts; `None` when nothing is left.
  pub next: Option<PageKey>,
}
```

- **The cursor is exclusive.** `before` is inclusive in a `LinkQuery`, so the zome drops every link whose key is at or after the cursor.
- **Each item carries its key and its original hash.** The interface needs both to sort, merge and insert. Today it labels a listing with the hash of the revision it received (`lib/stores/requests.store.svelte.ts:135-138`). A create returns the same `PageItem`.
- **A read examines at most 100 index links.** It keeps walking past items it drops, until it has `limit` items, has examined 100 links, or has no link left.
- **`next` is the last link examined, not the last item returned.** So a page can be short, or empty, and still have a `next`. Only `next: None` means the end.
- **No offset, no total.** An offset shifts when an item arrives. A total is a separate read.

### 2. Index links are never re-dated

- **A listing's index link points at its original record and stays there.** An edit writes no index link. #687 already does this for the active lists.
- **An archive leaves the link in its bucket,** as #687 has it. The reader takes the latest revision and drops it unless its status is `Active`.
- **A delete removes the creator's own index link,** and only the creator may delete (#687).
- **The accepted link is written on entering accepted and removed on leaving it,** and otherwise left alone.

The order is when an item was posted, archived, or accepted, depending on the list.
An edit does not bump a listing.

**If several links name one item, the oldest wins.**
Without this, a member with a modified client could bump a listing by linking it again.
A read with `before` receives every older link of the anchor or bucket, so it can tell.
A read with `after` would hide the older link and show the duplicate as new, so no read uses `after`: the zome drops duplicates first, then applies `since` itself.

### 3. Where each collection's pages come from

| Collection | Source | Why |
|---|---|---|
| Active requests, active offers | weekly buckets | the lists every member opens, growing toward 5 000 |
| Archived requests, archived offers | one anchor | read rarely, newest archived first; the link points at the archived revision (`request.rs:700-708`), so the read walks back to the original for the item's hash |
| Accepted members and organisations, and the administrators' lists | one anchor | about 500 links; resolving is what costs, and a page resolves only its own |
| Listings of a service type | one anchor, the service type | each holds a fraction of the listings |
| Service type status lists | not paged | the filters need the whole vocabulary; resolving becomes batched |
| Inbox and conversations | not paged in the zome | already read as a delta per agent (`messaging/src/inbox.rs:168`); #640 renders a window |

**The bucket** is `requests.active.w{n}`, and the same for offers, with `n` the timestamp of the listing's create action in microseconds, divided by 604 800 000 000.

**The index of weeks** is an anchor, `requests.active.weeks`, with a link to each bucket that exists, written by whoever posts first in that week.
A path hash cannot be turned back into a week, so the link's tag carries `n`.
Two members posting first at once write two links; the reader keeps one per `n`.

**The reader skips weeks that start more than one hour ahead of its own clock,** before it reads their buckets.
Any agent can write a week link, nobody can remove it, and the validator has only the author's timestamp to check it against.
Without the skip, a modified client could date links ahead and put thousands of empty weeks in front of every first page.
A link to a future week is itself dated in the future, so asking for the index with `before` set to one hour ahead leaves these links out of the answer too.
**It also skips weeks before a fixed first week,** a constant in the coordinator, set to the week of the network reset that brings the buckets.
Without it, false weeks dated back to 1970 would put about 3 000 empty buckets behind the last real one.
Every first page of a list with fewer than 20 active listings would walk them, since an empty bucket counts nothing toward the 100 links examined.
With it, false weeks add at most one bucket per week since the reset.
A listing whose author's clock was set before that week is not listed.

**A page** reads the index, sorts the remaining weeks newest first, and starts in the cursor's week.
`before` applies in that week only; older buckets are read whole.

**The week leads the key** because a bucket and a timestamp can disagree.
The bucket comes from the listing's create action, and the index link is written a moment later, so a listing posted at the turn of a week can sit in week N with a link dated in week N+1.

Take A and C in week N+1, dated 5 ms and 0.5 ms after the turn, and S in week N, dated 1 ms after it.
B is in week N, dated before the turn.

- **By timestamp alone,** a page of two ends on C. The next page asks for links older than 0.5 ms, and S is lost.
- **With the week first,** the order is A, C, S, B. The next page enters week N with no `before`, and returns S, then B.
- **Refreshing upward,** a `since` of 0.8 ms falls in week N+1, and S is in week N. So a refresh also reads the bucket before the week of `since`.

#### What the integrity part adds to #687

#687 gives every link type a rule, and replaces #400.
At the commit read, two of its rules refuse this design:

- `ActiveRequests` may hang only from `requests.active`: a path base is one of a fixed list of names (`utils/src/links.rs:204-214`, and `links.rs:12`, `:32-38` of the requests integrity zome).
- Any link checked by `check_create` must have an empty tag (`utils/src/links.rs:351-353`), so the week cannot be named.

The integrity part therefore adds:

- **A bucket rule for `ActiveRequests` and `ActiveOffers`.** The validator reads the target with `must_get_action`, requires it to be a create, computes the week from its timestamp, and compares the base with that bucket's hash. The rest of #687's rule stays: the target is a listing of that kind, its author writes the link, only that author tombstones it, and the tag is empty.
- **`RequestWeeks` and `OfferWeeks`,** appended to each `LinkTypes`, never inserted. The base is the `weeks` anchor. The target must be the hash of the bucket built from the tag's `n`. `n` must be the week of the link's own timestamp or the one before. Any agent may write it, and nobody tombstones it.

This changes the DNA hash.
Until `v0.6.0` that costs one announced network reset, with test data recreated, and DNA changes are batched (`documentation/guides/versioning.md`).
So it should share the reset of #687 to #690 rather than cause another.

### 4. What a page costs

| Step | Reads |
|---|---|
| The index of weeks | 1 `get_links`, at most 52 distinct weeks a year |
| Buckets | 1 `get_links` for each week walked |
| Resolving `e` links examined | `e` `get_links` for updates and `e` `get`, sent as batches |

At a few hundred listings a week, a page of 20 reads one or two buckets.

**On a quiet network buckets cost more.**
At two listings a week, a page of 20 walks ten buckets, where one anchor would take one read.
Buckets can be fetched a few at a time, but that is still more work than today's single read.

**On a synced node, all of this is local,** with buckets or without.
Buckets do not spread load between synced nodes today, since each holds every anchor.
What they buy now is a bounded read: for a synced node, no scan of the whole list; for a member who has just joined, no download of it.
They also prepare for sharding, which has no date.
Archived listings stay in their buckets, so old weeks cost more links for each item shown.

**A refresh resolves only what is dated since, but reads more links than that,** because it cannot use `after`.
On buckets, its first call reads the index and two or three whole buckets.
On a single anchor, it reads every link of the anchor, as a first page does.
On a synced node this is a local read.
A member who has not synced downloads those links at each refresh, so the interface should not refresh a single-anchor list on a short timer.

### 5. After the first load

A list does not load again from nothing.
It keeps the time, by the reader's own clock, at which its first load or its last complete refresh began.

**New items.** The refresh asks for the same read with `limit: 100`, and `since` set to that time minus one day.

1. It merges what comes back by original hash, the newer key winning, so the overlap adds nothing twice. A member accepted again has a new link, and moves to its new place.
2. It asks for the next page until the refresh is **complete**: `next` is `None`, or is at or older than the list's own `next`. Below that point, scrolling brings the items, so any that come back are ignored.
3. It moves its saved time only when complete, so many arrivals leave no gap.
4. After five pages, 500 links, it gives up, drops the list, and loads the first page again. The next refresh does not fail the same way, since a list of one page has its own `next` close to the top.

The overlap covers clocks that disagree and links that arrive late.
The reader's clock is used rather than the newest link's date, since one listing dated in the future would otherwise hide everything after it.
A listing written offline and synced more than a day later appears at the next full load.

**Edits and removals further down.** Neither gives an item a new index link, so `since` cannot see them.
A second read does: `get_changed_requests` takes up to 100 pairs of original hash and revision held.
It returns the latest record of each listing whose revision moved, and the hashes of those archived or deleted.
It costs one `get_links` and one `get_details` of the original per pair, and a `get` only for what moved.
The `get_details` is needed because #687 leaves the update links in place when a listing is deleted, so only the tombstone on the original tells.
A listing it cannot read is left out of the answer, and its row stays.
The interface calls it at each refresh for the rows on screen, and when a listing is opened.
Rows off screen can be stale until they scroll back.

Members and organisations use the same pair of reads.
To learn who left, the refresh compares the members held with the accepted index, which is one read.

### 6. What the interface asks for

| Moment | Request | What shows |
|---|---|---|
| First paint | `{ limit: 20 }` | skeleton rows, then the page |
| The sentinel, five rows before the end, is visible | `before: next` | next page loading, below the last row |
| `next` is `None` | nothing | end of list |
| The member creates a listing | nothing: the create returned a `PageItem` with its key in the active list | the row at its key; an open service type list, which has other keys, gets it at its next refresh |
| Others post | the refresh | "N new" above the list, applied on click or at the top, never pushing the rows being read |
| An item is edited, archived or removed | `get_changed_*` | the row changes or leaves in place |

- **A short page cannot stall the list.** After each page, if `next` is set and the sentinel is still visible, the interface asks again without waiting for a scroll. After five calls in a row that return no item, it stops and offers **Look further**.
- **One stored list per collection and filter,** keyed by original hash and sorted by key. A filtered list has its own keys and its own gaps, so it is never merged into the main one. Records can share a cache.
- **`createPaginatedFetcher` becomes** `(input: PageInput) => Effect<Page<T>>`.
- **Members and organisations are listed by when they were accepted.** Finding one by name is search.

**Callers that need the whole list** break when the reads page:

| Caller | What it moves to |
|---|---|
| `AddOrganizationMemberModal.svelte:43`, `AddOrganizationCoordinatorModal.svelte:43` | member search, loading the remaining pages |
| `routes/(public)/service-types/[id]/+page.svelte:120-121`, `routes/admin/service-types/[id]/+page.svelte:121-122` | the service type read, paged |
| the My filter (`useRequestsManagement.svelte.ts:122-125`, `useOffersManagement.svelte.ts:102-105`) | the member's own reads, whole, as the search note settles |
| `useHreaDashboard.svelte.ts:74-81` | every page in turn, since it counts and names everything |
| the hREA test page (`ProposalManager.svelte:92-93`) | the same |

`hasActiveRequests` and `hasActiveOffers` load a whole list to answer yes or no, and no screen calls them, so they can go.

### 7. Filters

The search note (#632) settles them.
A service type filter pages from the service type's own links, with this signature.
There is one link per listing, to its original record, written at creation.

Two steps lead there:

- **#674, merged,** made the read return each active listing once, as its latest revision, and removed the dead tag reads. It does not page. It keeps a link only when its target is the latest revision (`request.rs:738-772`), so that test must change in the same PR that points links at originals, or every edited listing disappears. That PR can land before the next network reset, so the read first resolves each target to its original and keeps one per original, since older links name revisions.
- **#689, open,** fixes a listing's service type in validation, so no edit needs to move its link. Its update still links each new revision, and that write must go.

## Follow-up issues

| Issue | Builds |
|---|---|
| #637 | buckets, the index of weeks and their rules; paged requests and offers, active and archived; the refresh and `get_changed_*` |
| #638 | paged members and organisations; the accepted link left alone while accepted; one sorted list, which closes #610 |
| #640 | long conversations render a window |
| #633 | the paged service type read, with links to originals; #674 did the rest |
| requests-offers-design-system#107 | the states of decision 6 |
| #103 | first-page and tenth-page latency at 5 000 listings, one anchor against buckets, on synced nodes and on one that has just joined |
| new, after #688 | `check_if_entity_is_accepted` (`status.rs:270-279`) reads the whole accepted index to answer for one member, at every request, offer, message and more. It should read that member's current status, through `EntityStatus`, as `get_latest_status_for_entity` does (`status.rs:186-213`) |

That last change waits for #688.
On `dev`, any agent can point a member's status at another `Status` record (`validation.md`, the `StatusUpdates` row), so the switch would let a member pass as accepted.
`get_user_status_link` is not a substitute: its link is written once, at profile creation, and points at the first status (`users_organizations/src/user.rs:45-53`).

## Open

1. **Title, status and service type in the link tag.**
   #631 asks for them, so that a list page needs no `get` per item.
   It conflicts with decision 2: a link that is never rewritten cannot follow a title or a status that changes.
   It also conflicts with #687, which requires these tags to be empty.
   Recommended: empty tags for beta 1.
   If #103 shows that resolving is what costs, only fixed facts could go there: the service type (#689) and the mediums (#690).
2. **Listings dated in the future.**
   A modified client can pin its listing to the top by dating it ahead, and validation has no clock.
   Recommended: the reader leaves out an index link dated more than one hour ahead of its own clock, and does not count it among the 100 examined, or future links could fill a read by themselves.
   The listing shows once that time has come.
3. **The week as bucket size** is a guess from the beta's targets.
   Recommended: keep it unless #103 says otherwise before the integrity part lands.
