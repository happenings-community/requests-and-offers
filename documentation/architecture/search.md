# Search: filters, text search, and the way to matchmaking

Design note, 2026-12-24, for #632.
Status: proposed.
It settles what a member can filter on, which part runs in the zome, how the indexes stay correct, and how matchmaking would read them later.
It writes no code: #633 (SC8) builds the beta 1 part.

It rests on the pagination note (#626), not merged yet: its `PageInput` and `Page`, its cursor, its bound of 100 links examined, and its rule that an index link is never re-dated.

File references are to `dev` at `aca22995`.
Coordinator paths are relative to `dnas/requests_and_offers/zomes/coordinator/`, integrity paths to `dnas/requests_and_offers/zomes/integrity/`, and interface paths to `ui/src/`.
Five open PRs matter here and were read at these commits: #687 (`9e33e45b`), #689 (`2de36209`), #690 (`a43b429a`), and above them #697 (`7c181b16`) and #698 (`baa4e298`), which lets people post for an organisation and turns a delete into a removal.
Holochain references are to the 0.7.0 crates.

## Words

- **Driving index.** The one set of links a filtered read walks and pages.
- **Examined.** An index link the read looked at, whether or not its listing matched.

## What exists on `dev`

No screen filters listings by service type.
The lists search title and description over everything loaded (`lib/composables/search/useRequestSearch.svelte.ts:45-59`), after an All, My or Organization toggle (`lib/composables/domain/requests/useRequestsManagement.svelte.ts:114-139`).

| Filter | What backs it | State |
|---|---|---|
| Request or offer | two zomes, two active lists (`requests/src/request.rs:202`, `offers/src/offer.rs:201`) | works |
| Service type | `ServiceTypeToRequest` and `ServiceTypeToOffer` links (`service_types/src/service_type.rs:669-697`) | since #674, returns each active listing once, as its latest revision, unpaged; the service wrappers have no caller |
| Medium of exchange | `MediumOfExchangeToRequest` and `MediumOfExchangeToOffer` links (`mediums_of_exchange/src/medium_of_exchange.rs:521-568`) | returns the linked revision, stale or archived; no service wrapper |
| Timeframe | a field: a preset, or a window of dates (`requests/src/request.rs:29-31` in integrity, `dnas/requests_and_offers/utils/src/types.rs:110-131`) | no index, no filter |
| Organisation | `OrganizationRequests` and `OrganizationOffers` links (`requests/src/request.rs:246-269`, `offers/src/offer.rs:252-275`) | returns the original revision, archived ones included |
| Location | listings have no such field (`requests/src/request.rs:22-61` in integrity) | nothing |

An edit is what clutters the two catalogue indexes.
`update_request` links the service type and the mediums again from the new revision (`requests/src/request.rs:439-452`), and the older links stay, because the update looks for existing links on the new revision only (`service_types/src/service_type.rs:871-905`).
#674, merged as `ebef81ba`, repaired what the service type read returns and removed the dead tag reads. It does not page, and it left the links as they are.

## Decisions

### 1. One driving index, then checks

A filtered read walks one index, resolves each listing to its latest revision, and checks everything else on that revision.
It never needs an index per combination.
A listing must be read anyway to be shown, so a check costs only the listings read and then dropped.

Rejected: intersecting two indexes.
`LinkQuery` has no limit (`holochain_zome_types-0.7.0/src/query.rs:81-99`), so it would read every link of a popular medium to save a few record reads.

### 2. What runs where at beta 1

| Filter | Beta 1 | Later |
|---|---|---|
| Request or offer | which list is open; there is no mixed list | a mixed list keeps one cursor per kind |
| My listings | **zome**: the member's own reads, returned whole | the same |
| Service type | **zome**: the driving index | the same |
| Medium of exchange | loaded page | zome check; its own index drives when the medium is rare |
| Timeframe | loaded page | zome check, never an index |
| Organisation the listing was posted for | loaded page, as the toggle does today | drives its own list, once its read is paged and leaves out archived listings (#698 repairs the rest) |
| Location | none | decision 7 |

With no service type chosen, the active list drives.
Filters apply to active listings; the archived list keeps its text search and My.

**My cannot stay a check on the loaded page.**
Today it filters the loaded list by creator (`lib/composables/domain/requests/useRequestsManagement.svelte.ts:122-125`, `lib/composables/domain/offers/useOffersManagement.svelte.ts:102-105`), so once lists page, a member's older listings would go missing.
It calls `get_user_active_requests` and `get_user_archived_requests` instead (`requests/src/request.rs:309-337`), or `get_user_active_offers` and `get_user_archived_offers` (`offers/src/offer.rs:315-343`).
The My listings page already uses them (`lib/components/shared/listings/MyListings.svelte:92-95`).
#698 adds a third read for the listings that were removed, `get_user_removed_requests` and its twin for offers.
They are not paged, since one member's listings are few, and the other filters then check the whole result.

"Organisation" means the one named when the listing was posted, not every organisation its author belongs to.

**Timeframe** has no index because it can be edited, and because a window ends with the clock while no write happens.
The filter asks "possible within 3, 14 or 30 days", the turnarounds the presets already mean (`dnas/requests_and_offers/utils/src/types.rs:103-109`).
A preset matches when its turnaround fits, a window when it has not ended and starts within that time.
Flexible always matches, and so does a listing that gives no timeframe, which is an optional field.

### 3. The index is written once

- **Layout.** Base: the service type's original record. Target: the listing's original record. Tag: empty. One link per listing. A medium's index takes the same shape when it comes to drive, and an organisation's has it already (`requests/src/request.rs:91-103`).
- **Written at creation, never on edit.** #689 holds a listing's service type fixed, and #690 its mediums, so an edit has nothing to change. Both PRs still link each new revision on edit, and that write must go. The index then pages as decision 2 of the pagination note requires.
- **If SC8 lands before #689,** an edit that changes the service type removes the old link and writes one under the new type. That listing joins the new list at the date of the edit.
- **The oldest link wins.** If two links name one listing, the reader keeps the oldest, as in the pagination note. Without this, a modified client could bump a listing by linking it again. A refresh therefore never passes `after` to `get_links`, which would hide the older link: the zome reads the type's links, drops duplicates, then applies `since`.

Two changes must land together with this, or edited listings vanish or lose their details:

- **The read on `dev` keeps a target only when it is the latest revision** (`requests/src/request.rs:738-772`). Once links name the original, that test drops every edited listing. The read must go from original to latest instead.
- **The interface reads a listing's service type, mediums and organisation from the revision it was given** (`lib/stores/requests.store.svelte.ts:167-197`). It must start from the original record, or read the fields #689, #690 and #698 put on the entry: the service type, the mediums and the organisation. The organisation already looks wrong today on an edited listing: its link hangs from the original only, and `get_request_organization` does not walk back to it (`requests/src/request.rs:291-307`).

**Links already on the network name revisions,** and #633 needs no DNA change, so it can land before the next reset.
Until that reset, the read resolves each target to its original first (`resolve_chain_root`), and keeps one per original, at its oldest link.
One fault remains until then: a listing whose service type was changed by an earlier edit also shows under its old type.

The service type's links stay on one anchor, as the pagination note proposes.
If a type grows too large, it takes that note's weekly buckets.

### 4. Correct because the record decides

The index says which listings to look at.
The latest revision says whether to show them.

| Event | Index | What the reader does |
|---|---|---|
| Edit | nothing written | shows the latest revision, in the same place; a row already on screen learns of it through the pagination note's `get_changed_*` |
| Archive | the link stays, as in the pagination note | drops it: the status is not `Active` |
| Delete, on `dev` | the link is removed | drops it: the record no longer reads, even if the link lingers |
| Remove or restore, with #698 | nothing written: a removal is a revision, and validation refuses a delete | drops it while the status is `Removed`, and shows it again in the same place once restored |
| Service type rejected or retired | nothing written | the picker no longer offers it; the listings stay in the active list |
| Author suspended | nothing written | the accepted-member check of #221, in the shared resolver, so every filter inherits it |

On `dev`, rejecting an approved service type removes the links of all its listings (`service_types/src/service_type.rs:451-490`); that clean-up can go.

### 5. A page, and a page that comes back short

The filtered reads take the pagination note's `PageInput` and return its `Page`.

1. Read the service type's links with `before` set to the cursor.
2. Resolve each target to its original, keep the oldest link of each, sort newest first, drop links at or after the cursor.
3. Resolve listings in batches, keeping the active ones, until `limit` are found, 100 links are examined, or no link is left.
4. Return them, with `next` at the last link **examined**, not the last one kept. The key's `week` is 0, since this index is a single anchor.

So a page can be short, or empty, and still have a `next`.
Only `next: None` means the end.

**A cursor belongs to its index.**
The same listing has a different link, and so a different key, in the active list and under its service type.
Changing the service type starts again from the first page; changing a check on the loaded page does not.

**A filtered list is its own list in the store.**
Merged into the main list, an old match would sit below a gap nobody has loaded.
The records can share a cache; the order cannot.
Each `PageItem` carries the key and the original hash the store needs for that.

**Two filters, worked through.**
A member picks "Web design" and one medium of exchange.
Say the type has 240 links, a quarter of them archived, and one active listing in four names that medium.

- The type drives. To fill 20, the zome examines about 27 links and drops about 7 archived listings.
- The page keeps 5 of the 20, those that name the medium.
- The interface asks for the next page by itself, until 20 match or 100 listings have been loaded for this filter.
- Here it stops after four pages: 80 loaded, 20 shown.

Add a timeframe that one in five passes, and 100 loaded listings give about 5 matches.
The interface then stops, says so, and offers **Look further**, which loads up to 100 more.
It cannot wait for a scroll, since a short list may have nothing to scroll.

**Two limits stop it, whichever comes first.**
This one counts listings loaded: 20 matches, or 100 loaded.
The pagination note's counts calls: five in a row that return no item, as when a stretch of the index is all archived.
A listing that loads and fails a check counts toward the 100, and is an item for the five.
Both lead to the same **Look further**, which starts both counts again.

**Moving the checks into the zome later** changes no DHT cost, since the same listings are read; it saves passing dropped ones to the interface.
It becomes one read per kind, `find_requests({ filter, page })`, with a fixed choice of driver: organisation, then service type, then a rare medium, then the active list.
A medium is worth driving when fewer than one listing in five names it: below that, 100 examined links no longer fill a page of 20.

### 6. What it costs on the DHT

| Operation | Cost |
|---|---|
| Create | 2 links for the service type (`service_types/src/service_type.rs:772-786`) and 2 for each medium (`mediums_of_exchange/src/medium_of_exchange.rs:627-641`), as on `dev` |
| Edit | no index link; `dev` writes all of the above again |
| Timeframe, text, any other check | nothing written; the reads of the listings it drops |
| One filtered page, `e` links examined | 1 `get_links` on the type, `e` `get_links` for update links, `e` `get`; until the reset, also a walk back to the original for every link of the type |

Each link is three ops (`holochain_types-0.7.0/src/op.rs:322`).
Both host calls take a list and run ten at a time (`holochain-0.7.0/src/core/ribosome/host_fn/get.rs:37`, `holochain-0.7.0/src/core/ribosome/host_fn/get_links.rs:63`), so the reads of a page should go out as batches.
The one `get_links` still carries every link of the type older than the cursor, and the authority reads them all (`holochain_cascade-0.7.0/src/authority.rs:145-155`).

A synced node holds every base and reads it from its own store; until it has synced, a new member reads from the network.
The pagination note gives the sources.

### 7. Members and organisations use the same model

This answers the request on #632: yes, the same driving index, checks, cursor and wording cover both lists.
The accepted list drives by default, and only accepted members and organisations are shown, whatever index drove.

| Filter | On `dev` | Beta 1 | Later |
|---|---|---|---|
| Members: Advocate or Creator | a field (`users_organizations/src/user.rs:22-23` in integrity), filtered in the interface (`lib/composables/search/useUserSearch.svelte.ts:61-64`) | loaded page | zome check |
| Members: service types they offer | a `ServiceTypeToUser` link type and a read (`service_types/src/service_type.rs:700-711`), but no profile skill to fill it; #687 refuses the link until there is one | none | drives, once profile skills exist |
| Members: organisation | `OrganizationMembers` links (`users_organizations/src/organization.rs:230-240`) | the organisation's own page | drives |
| Organisations: what they work on | nothing but the description | text search | open question 3 |
| Location, both | a free text field (`user.rs:31`, `organization.rs:18` in integrity) | no filter | below |

Skills change over time, unlike a listing's service type, so their links are added and removed with the profile.

**Location is asked for only where the network chooses to.**

- The choice is a DNA property, off by default, set when the network is created. Today the only property is the progenitor key (`dnas/requests_and_offers/utils/src/dna_properties.rs:23-25`).
- The field becomes optional, and where the property is off, validation refuses any value in it. No form asks for it, and nothing can be shown or filtered.
- Where it is on, giving it stays optional, for members, organisations and listings alike.
- It is only ever a check on loaded records. It never goes in a link, a tag or a path: an index of who lives where is a list a network should not publish.

`dev` is not there yet.
Both fields always exist, no rule reads them (`user.rs:60-83`, `organization.rs:101-117`), and the organisation search matches on location (`lib/composables/search/useOrganizationSearch.svelte.ts:53-60`).

### 8. Text search at beta 1

Text search reads the title and description of the listings loaded, and says so.
It loads more by the rule of decision 5: once typing pauses, the interface asks for the next page by itself until 20 match or 100 listings have been loaded, then offers **Look further**.
So "Scroll for more" is never the only way on, since a search with few matches leaves nothing to scroll.
Whether a search in the zome should follow instead of the button is still the team's to settle (requests-offers-design-system#118).

| State | Text shown |
|---|---|
| No search | "60 requests loaded" |
| Searching, still loading | "7 matches in the 60 requests loaded. Loading more…" |
| Searching, stopped at 100 | "7 matches in the 100 requests loaded." with **Look further**, and "or filter by service type" |
| Stopped at 20 matches | "20 matches in the 80 requests loaded." with **Look further** |
| With a service type, still loading | "7 matches in the 40 Web design requests loaded. Loading more…" |
| No match, stopped at 100 | "No match in the 100 requests loaded." with **Look further** |
| List fully loaded | "7 matches in all 84 requests." |
| My | "2 matches in all 9 of your requests." |

Today's "60 in all" (`lib/components/requests/RequestFilterControls.svelte:59-63`) becomes false once lists page.
"All" appears only when `next` is `None`, or under My, which is read whole.

**What would justify more:** testers often fail to find a listing that exists, or 100 loaded listings regularly miss in one service type.

- **First step, a local copy.** The client loads the remaining pages in the background and searches them. A description is at most 1 000 bytes (`requests/src/request.rs:75-78` in integrity), so 5 000 listings hold at most 5 MB of descriptions.
- **Then a word index in the zome,** only if a client can no longer hold the lists. It costs a link per distinct word: 60 words are 180 ops, and each edit adds and removes some.

## Matchmaking, past beta 1

**The offers that fit a request:**

1. Take the request's service type and walk its `ServiceTypeToOffer` links, newest first, with the same cursor.
2. Resolve each offer, as any filtered page does.
3. Keep those that are active, by an accepted member other than the requester.
4. Check the terms: at least one medium in common, the same interaction type, and timeframes that can meet.
5. Rank what is left in the interface, and say how many offers were examined.

A window that has ended meets nothing.
Two windows meet when they overlap; a preset meets a window when its turnaround, counted from now, ends before the window does.
Any other pair meets: Flexible, two presets, or a missing timeframe.

**The reverse** is the same query over `ServiceTypeToRequest`.
No new index is needed.

**Cost.**
For `c` offers examined: 1 `get_links` on the type, `c` for update links, `c` `get`, so about 201 reads for 100 offers.
The accepted-member check adds what #221 decides it costs.
The total grows with the offers of one service type, not with the network.

**A Service Exchange has to match both ways.**
The offerer must also want something the requester offers.
That adds a read of each remaining offerer's requests, and one `get` per request found.
`get_user_requests` cannot serve it as written, since it reads local links only (`requests/src/request.rs:236-241`).

It runs when a member opens their own listing.
Nothing is written: a stored match would go stale, and would publish who needs whom.

## What lands when

| | Work |
|---|---|
| **Beta 1, #633 (SC8), coordinator and interface** | index links written once from the original record; the service type reads paged as in decision 5; the read on `dev` adapted, links that name revisions included; Sweettest for a page past the first, a short page, and an edited listing keeping its place |
| **Beta 1, with #637** | the service type picker, My from the member's own reads, the checks on the loaded page, **Look further**, the wording of decision 8, a separate store list per filter |
| **Needs an integrity change, so a new DNA hash** | #689, #690, #697 and #698; tighter rules on the index links (follow-up 1); the location property; profile skills; anything in a link tag |
| **Later** | follow-ups 4 to 7 |

SC8 itself needs no integrity change.

## Follow-up issues, proposed

1. **Tighten the listing index links, with #689 and #690.** Both leave the writer and the tombstone open, because an edit by someone else writes those links: an administrator, or with #698 anyone holding ManageListings for the listing's organisation. Without that write, the rule can be: written by the listing's author, naming its original record, tombstoned by that author only. The edit paths and the rejection clean-up must stop touching the links first. Beta 1.
2. **Repair the organisation's listing reads:** active only, and paged. #698 already returns the latest revision and leaves removed listings out. Beta 1 if it fits.
3. **Location as a network's choice:** the DNA property, the optional field, the validation rule. Before any location filter.
4. **Profile skills,** for members and organisations. Later.
5. **Combined filters in the zome,** with the medium as a driver. Later.
6. **A local copy for text search.** Later.
7. **Matchmaking.** Later.

## Not verified

- Nothing was run. Behaviour on `dev` and in the PRs is read from the code.
- How long a new member takes to sync, and so how long their reads go to the network. #103 measures it.
- The proportions in the worked example. They are illustrations, as is the limit of 100.

## Open

1. **Facts in the link tag.**
   Open question 1 of the pagination note, which recommends empty tags for beta 1.
   For filters, the medium is the fact worth having: with #690 it is fixed, and in the tag it would let a read drop a listing without resolving it.
   Recommended: the same, empty for beta 1, then decide on #103's numbers.
2. **Finding a member by name.**
   Members page by the date they were accepted, so someone met in person may be many pages down.
   Recommended: typing in the member or organisation search loads the remaining pages, showing progress. At 500 members that is about what opening the list costs today (`lib/stores/users.store.svelte.ts:536-556`).
3. **What an organisation works on.**
   It can be declared as service types, or derived from its listings.
   Recommended: declared, in the same shape as profile skills. An organisation that has posted nothing yet still works on something.
4. **Location as free text, or a list each network sets.**
   Recommended: a list. Free text cannot be filtered reliably, and a list lets a network choose how coarse a place is.
5. **#689 before SC8.**
   Recommended: that order. A fixed service type removes the case where an edit moves a listing between lists.
