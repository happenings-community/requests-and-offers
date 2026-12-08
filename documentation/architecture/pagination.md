# Pagination: how collection reads page

Design note, 2026-11-30.
Status: proposed, for beta 1 (a public beta aiming at 500 members, 5 000 listings, and 100 members joining within one hour).
It settles the read signature every collection read takes, where each collection's pages come from, how a page keeps its order, and what the interface asks for.
It writes no code: SC2, SC3 and SC5 build it, and DS2 draws its states.

File references are to `dev` at `fb7092e8`.
Coordinator paths are relative to `dnas/requests_and_offers/zomes/coordinator/`.
Holochain references are to the crate sources `Cargo.lock` resolves (`hdk` 0.7.0, `hdi` 0.8.0) and the matching conductor crates (`holochain`, `holochain_cascade`, `holochain_state` 0.7.0); every file cited below is identical in 0.7.1, except that `get_authority_link_creates` moves from line 1926 to 1938 of `reads.rs`.

## Words

- **Index link.**
  A link from an anchor to an item, whose only job is to list it: `ActiveRequests` from `requests.active`, `AcceptedEntity` from `users.status.accepted`.
- **Anchor.**
  A `Path` hash used as a link base.
  No entry is written for it (`hdk-0.7.0/src/hash_path/path.rs:107-114`).
- **Bucket.**
  An anchor that holds the index links of one slice of time, here one week.
- **Cursor.**
  The position of the last index link a page returned: its timestamp and its `create_link_hash`.
- **Resolving.**
  Turning an index link into the record the list shows: the latest revision of its target.

## What exists on `dev`

Every collection read is one `get_links` on one anchor, then a resolve of every link it returned.
None takes a limit, an offset or a cursor.

| Read | Anchor | Code | Resolving |
|---|---|---|---|
| `get_active_requests` | `requests.active` | `requests/src/request.rs:201-215` | per link, a `get_links` for `RequestUpdates` (`request.rs:141-160`), then one batched `get` (`request.rs:166-183`) |
| `get_active_offers` | `offers.active` | `offers/src/offer.rs:200-216` | the same, `offer.rs:142` and `offer.rs:167` |
| `get_archived_requests`, `get_archived_offers` | `requests.archived`, `offers.archived` | `request.rs:217-229`, `offer.rs:224` | the same |
| `get_accepted_entities("users")` and `("organizations")` | `{entity}.status.accepted` | `administration/src/status.rs:256-267` | none in the zome: it returns links, and the UI resolves each one with two zome calls in sequence, the user then its status (`ui/src/lib/stores/users.store.svelte.ts:535-558`; `E.all` without a `concurrency` option runs sequentially, `node_modules/effect/src/Effect.ts:895`) |
| `get_all_users` (administrators) | `users` | `users_organizations/src/administration.rs:7-21` | none in the zome, links only |
| `get_all_organizations_links` | `organizations`, or the accepted index for non-administrators | `users_organizations/src/administration.rs:38-55` | links only |
| `get_pending_service_types`, `get_approved_service_types`, `get_rejected_service_types` | `service_types.status.{pending,approved,rejected}` | `service_types/src/service_type.rs:15-17`, `:260-313` | per link in a loop, a `get_links` and a `get` (`service_type.rs:159-180`, `:305-311`) |
| `get_requests_for_service_type`, `get_offers_for_service_type` | the service type's hash | `service_types/src/service_type.rs:656-682` | per link, a `get` of the link target (`service_type.rs:644-654`): the revision linked, not the latest, and archived listings are not left out |

Three things on `dev` move an item's index link, so its timestamp is not when the item joined the list:

- **An edit rotates the listing's index link.**
  `update_request` deletes the `ActiveRequests` link and writes a new one to the new revision (`request.rs:396-426`); `update_offer` does the same (`offer.rs:402-432`).
  An edited listing jumps to the top of a list ordered by link time, and every edit leaves one more `DeleteLink` on the anchor.
- **A status change rewrites the accepted index link.**
  `update_entity_status` deletes the `AcceptedEntity` link and writes it again when the new status is accepted (`status.rs:435-446`), so a member whose status is touched moves in a list ordered by link time.
- **The UI sorts nothing.**
  No store or page under `ui/src/lib/stores`, `ui/src/lib/composables/domain` or `ui/src/routes/(public)` calls `sort`; lists render in arrival order.
  That is the shape #610 describes.

Two pieces of the UI wait for this decision and fit it badly:

- `createPaginatedFetcher` (`ui/src/lib/utils/store-helpers/fetching-helpers.ts:257-289`) takes an `offset` and a `limit` and expects `{ entities, total, hasMore }`.
  Nothing uses it: its only other mention is the re-export at `ui/src/lib/utils/store-helpers/index.ts:72`.
- `PAGINATION` (`ui/src/lib/utils/constants.ts:39-46`) sets `DEFAULT_PAGE_SIZE: 20`, `MAX_PAGE_SIZE: 100` and `SEARCH_LIMIT: 50`.
  Nothing reads it.

## What Holochain 0.7 gives a paging read

- **`LinkQuery` filters, it does not limit.**
  Its fields are `base`, `link_type`, `tag_prefix`, `before`, `after` and `author` (`holochain_zome_types-0.7.0/src/query.rs:81-99`).
  There is no limit, offset or order field.
- **`before` and `after` are inclusive, on the link's own action timestamp** (`holochain_state-0.7.0/src/dht_store/reads.rs:1154-1155`, applied at `:1183-1192`).
- **Links come back in timestamp order, oldest first** (`reads.rs:1205`, and `:1301` for the read with the call's scratch space).
  Links with the same timestamp have no defined order between them, so a cursor needs a tie-breaker.
- **The authority reads every create on the base, then filters.**
  `handle_get_links` loads all link creates of the base (`holochain_cascade-0.7.0/src/authority.rs:145-152`, through `get_authority_link_creates`, `reads.rs:1926-1937`), applies the type, tag, author and time filters in memory (`authority.rs:259-298`), and returns every `DeleteLink` on the base unfiltered (`authority.rs:153`).
  A `before` cursor shrinks what crosses the wire, but only to "every link older than the cursor": a page from one anchor still carries the whole rest of the list, and the authority still reads all of it.
- **A node that is an authority for the base reads locally,** even with `GetStrategy::Network` (`holochain_cascade-0.7.0/src/lib.rs:501-512`).
  How many of 500 nodes hold a given anchor depends on their storage arcs, which I could not verify for this network; Wind Tunnel (#103) measures it.
- **A batched `get` keeps the order it was asked in,** ten in flight at a time (`holochain-0.7.0/src/core/ribosome/host_fn/get.rs:37`, `buffered(10)`).
- **`count_links` exists** (`hdk-0.7.0/src/link.rs:200-201`) and goes to the network (`holochain_cascade-0.7.0/src/lib.rs:582`).
  A total is a separate read, never part of a page.
- **`TypedPath::ensure` and `children`** keep a tree of paths with links between them, and `children` deduplicates the child links by tag (`hdk-0.7.0/src/hash_path/path.rs:15-30`, `:119-139`).
  Those links need a link type of their own.
- **Timestamps are the author's.**
  System validation requires only that an action is not dated before the previous one on its author's chain (`holochain-0.7.0/src/core/sys_validate.rs:246-256`).
  I found no bound ahead of real time.
  A modified client can date its listing in the future and sit at the top of a newest-first list until real time catches up.

## Decisions

### 1. One read signature

Every paged collection read takes a `PageInput` and returns a `Page`:

```rust
pub struct PageInput {
  /// How many items, clamped to 1..=100 (PAGINATION.MAX_PAGE_SIZE). Default 20.
  pub limit: u16,
  /// The `next` of the previous page; `None` for the first page.
  pub before: Option<PageCursor>,
}

pub struct PageCursor {
  /// The index link's action timestamp.
  pub timestamp: Timestamp,
  /// The index link's create action: breaks ties between equal timestamps.
  pub create_link_hash: ActionHash,
}

pub struct Page<T> {
  pub items: Vec<T>,
  /// Where the next page starts; `None` when the list has no more.
  pub next: Option<PageCursor>,
}
```

- **The order is newest first, by `(timestamp, create_link_hash)` descending.**
  The key is total: no two index links share a create hash.
- **The cursor is exclusive.**
  Since `before` is inclusive, the zome asks with `before = cursor.timestamp` and drops every link whose key is at or after the cursor.
- **`next` comes from the last index link the page used, not the last item.**
  An item that fails to resolve is skipped (as `get_latest_request_records` already skips, `request.rs:172`), so a page may hold fewer than `limit` items; `next` still moves past it.
- **The UI treats the cursor as opaque.**
  It passes back what it got, so a change in how the zome finds a page (decision 3) never changes the signature.
- **No offset, no total.**
  An offset shifts when an item arrives at the head, so a second page repeats or skips items; a cursor does not.
  A total costs a network read the list does not need; where a count is shown it is a separate `count_links` read.

Rejected: a page number, for the offset reason; a cursor on the item's own action hash, because an index read can only be filtered by link time.

### 2. Index links are never re-dated

A page keeps a stable order across reads only if the key of an item does not move.
So the write paths change, in the same pull requests as the reads:

- **An edit no longer rotates the listing's index link.**
  The `ActiveRequests` and `ActiveOffers` links point at the listing's chain root and stay there; the latest revision is resolved through `RequestUpdates` and `OfferUpdates`, which are already anchored at the chain root (`request.rs:428-437`).
  An edited listing keeps its place, and the anchor stops gathering a `DeleteLink` per edit.
- **A status update writes the accepted index link only when the status enters or leaves accepted.**
  An update from accepted to accepted leaves the link alone (`status.rs:435-446` today deletes and rewrites it).
- **The order is when an item was posted, or when a member was accepted.**
  An edit does not bump a listing; bumping by edit is the oldest way to spam a board.

### 3. Where each collection's pages come from

There are three options.

| Option | Wire per page | Authority work per page | Anchor load | Cost to write |
|---|---|---|---|---|
| A. Slice one anchor | every link older than the cursor, plus every delete | every create on the anchor | one anchor takes every read | none |
| B. Slice one anchor in time windows (`after` and `before`) | the window | every create on the anchor | one anchor takes every read | none |
| C. Weekly buckets with an index | one or two buckets | one or two buckets | spread over a new anchor each week | a second link on create, and a link type for the index |

A costs as much on page ten as the whole list costs today.
B bounds the wire but not the authority, and leaves one anchor taking every read of the network's busiest list; it also needs a floor to know where the list ends.
C bounds both, and puts each week's links at a different place on the DHT.

The recommendation splits by size:

| Collection | Source | Why |
|---|---|---|
| Active requests, active offers | C, weekly buckets | the two lists every member opens, and the two that grow toward 5 000 |
| Archived requests, archived offers | A, one anchor | read rarely, by the listings' owners and administrators |
| Accepted members (`users.status.accepted`), accepted organisations | A, one anchor | at most about 500 links; reading every link is cheap, resolving every record is what costs, and a page resolves only its own |
| All users, all organisations (administrators) | A, one anchor | the same size, read by a handful of agents |
| Listings for a service type | A, the service type as base | each service type holds a fraction of the listings |
| Service type status paths | not paged | the catalogue is a vocabulary the filters need whole; resolving moves to one batched `get` instead of the loop at `service_type.rs:305-311` |
| Inbox and conversations | not paged in the zome | already one base per agent, read as a delta (`messaging/src/inbox.rs:168`); SC5 renders a window over what is held |

#### The bucket shape

- **A bucket is a week:** `requests.active.w{n}` and `offers.active.w{n}`, with `n = timestamp_micros / 604 800 000 000`, computed from the listing's create action timestamp.
  Integer weeks need no calendar code in wasm.
- **The index:** the first create in a week ensures a link from `requests.active.weeks` to the bucket (an existence check, then a link, as `TypedPath::ensure` does at `path.rs:119-139`).
  A reader reads the index, at most 52 links a year, sorts the weeks newest first, and walks only weeks that exist.
  Two members creating the first listing of a week at once write two index links; the reader deduplicates by target.
- **A page walks buckets.**
  It reads the cursor's week with `before`, takes what it needs, and steps to the next older week until the page is full or the index has no older week; then `next` is `None`.
  Each `get_links` returns one bucket at most.
- **The order holds across a bucket edge.**
  The bucket comes from the listing's create action and the key from its index link, written later in the same call, so a link can sit in the week before its own timestamp's week.
  A page sorts everything it read before slicing, so the order inside one call holds; a page that ends exactly on such a straddler can be off by the few milliseconds between the two actions, which I accept.
- **Archive and delete** remove the link from its bucket, which they can find from the listing's create timestamp.
- **Validation.**
  The requests and offers integrity zomes validate no link type today (`integrity/requests/src/lib.rs`, and `validation.md`); #400 adds rules, and must accept a bucket as the base of `ActiveRequests` and `ActiveOffers`.

The index needs a link type of its own (`RequestWeeks`, `OfferWeeks`), appended to each integrity zome's `LinkTypes`, never inserted, as `integrity/administration/src/lib.rs:65-66` says.
That changes the DNA hash, so it lands before the beta 1 DNA is cut.

The alternative that avoids the integrity change is to walk computed weeks back to a floor set in the DNA properties (`utils/src/dna_properties.rs:23-25` holds only `progenitor_pubkey` today).
It changes the DNA hash too, through the properties, and pays one `get_links` per empty week, so it buys nothing.

#### What I could not settle without numbers

Whether one anchor is a hot spot at 500 members depends on how many nodes hold it, and a node that holds it reads locally.
If Wind Tunnel (#103) shows every node on the beta network holding full arcs, a single anchor costs only its local read, and option C buys less than the table says.
I still recommend C for the two listing lists, because it is cheap to write now and a DNA change after the beta opens means a new network.

### 4. What one page costs

```mermaid
sequenceDiagram
  participant UI as Requests list
  participant Z as requests zome
  participant I as requests.active.weeks
  participant B as week buckets
  participant D as DHT records
  UI->>Z: get_active_requests { limit: 20, before: cursor }
  Z->>I: get_links (at most 52 a year)
  I-->>Z: weeks that exist
  loop newest week at or before the cursor, until 20 links
    Z->>B: get_links(bucket, before = cursor.timestamp)
    B-->>Z: that week's links
  end
  Z->>Z: sort by (timestamp, hash) desc, drop at or after cursor, take 20
  Z->>D: 20 x get_links RequestUpdates from the chain root
  Z->>D: one batched get of 20 latest revisions (order kept)
  Z-->>UI: Page { items, next }
```

A page costs one index read, one or two bucket reads, twenty update-link reads and one batched get of twenty, whatever the size of the network.
Today the same list costs a `get_links` and a `get` per listing on the network, in the zome alone.

### 5. What the UI asks for

| Moment | Request | State drawn (DS2) |
|---|---|---|
| First paint | `{ limit: 20 }` (`PAGINATION.DEFAULT_PAGE_SIZE`) | skeleton rows, then the page |
| Scroll near the end (a sentinel five rows before the last) | `{ limit: 20, before: next }` | next page loading, below the last row |
| `next` is `None` | nothing more | end of list |
| The member creates a listing | none: the created record goes in at its key | the row appears at the top |
| A listing or member arrives from someone else | the first page again, on the store's refresh, merged by key | "N new" above the list, applied when the reader clicks it or scrolls to the top, never pushing the rows he is reading |
| An item is edited | none, or the refresh | the row changes in place |
| An item is archived, deleted or leaves accepted | none, or the refresh | the row leaves in place |

- **A store holds one list per collection, keyed by original action hash and kept sorted by the cursor key.**
  Pages append; a merged first page inserts by key.
  Nothing renders in arrival order, which is what SC3 needs for #610.
- **`createPaginatedFetcher` changes shape** to `(before: PageCursor | null, limit: number) => Effect<{ entities, next }>`.
  `offset`, `total` and `hasMore` go.
- **`hasActiveRequests` asks for `{ limit: 1 }`** instead of the whole list (`ui/src/lib/stores/requests.store.svelte.ts:852-855`).
- **Members and organisations are listed by when they were accepted, newest first.**
  Alphabetical order cannot be paged from an index ordered by time; it would need the name in the link tag, which on `AcceptedEntity` carries the grant (`status.rs:225-226`, validated at `integrity/administration/src/status.rs:267-277`).
  Finding a member by name is search.

### 6. Search

Already decided, and restated here in this note's terms: filters go to the zome, and the client searches only what it has loaded and says so ("Searching the 60 listings loaded; scroll for more, or filter by service type").

- **A service type filter** pages from `get_requests_for_service_type` and `get_offers_for_service_type` with the same signature, from the service type as base.
  Both must then resolve the latest revision and leave archived listings out, which they do not today (`service_type.rs:644-654`).
- **Tags have no backing on `dev`.**
  `get_requests_by_tag` and `get_offers_by_tag` (`request.rs:727-760`, `offer.rs:733`) call `get_service_types_by_tag` in the service types zome, which no longer exists: it went with the tags in `85bee1e9` (#49), the Sweettest file says so (`tests/sweettest/tests/service_types_status.rs:8-9`), and the `/tags/[tag]` page redirects with "Tags No Longer Supported".
  I have not run these two reads; by the code, each returns the error of a call to a missing function.
  Filters by tag need a decision of their own (open question 2).

## Follow-up issues

| Issue | Builds |
|---|---|
| SC2 | requests and offers: weekly buckets and their index, the paged `get_active_*` and `get_archived_*`, no rotation on edit, the paged service type filter |
| SC3 | members and organisations: the accepted link written only on entering or leaving accepted, paged accepted and administrator reads, one sorted store list (closes #610) |
| SC5 | long conversations render a window over the held messages |
| DS2 | the states in decision 5 |
| #103 | Wind Tunnel: first-page and tenth-page latency at 5 000 listings, with one anchor and with buckets, and how many nodes hold an anchor |
| new | `check_if_entity_is_accepted` (`status.rs:270-279`) reads the whole accepted index to answer for one member, and runs on every new request, offer and message (`request.rs:43`, `offer.rs:43`, `messaging/src/message.rs:380`, `:505`). It should read the member's own status link (as `get_user_status_link` does, `users_organizations/src/administration.rs:23-36`). Not paging, but the same anchor, read far more often |
| new | the tag reads: remove them, or back them with something (open question 2) |

## Open

1. **Buckets for beta 1, or a single anchor until Wind Tunnel says otherwise.**
   I recommend buckets now, because they need an integrity change and the beta network should not have to restart for it.
   This holds only if the beta 1 DNA is cut after SC2's integrity part lands; I did not verify the release plan.
2. **What a tag filter means now that service types have no tags.**
   Remove `get_requests_by_tag` and `get_offers_by_tag`, or give them a new meaning (the Technical and Non-Technical classification the `/tags` page mentions).
3. **Future-dated listings.**
   A modified client can pin its listing to the top by dating it ahead.
   Validation has no clock; a reader could hide items dated more than a few minutes ahead of its own clock.
   Not decided here.
4. **The week as the bucket size** is a guess from the beta's targets (5 000 listings over some months is a few hundred a week).
   Wind Tunnel can move it before beta 1; after, a new size means a second index alongside the first.

