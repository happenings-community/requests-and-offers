# Validation: what the network enforces, and its known limits

In Holochain the network's rules are the integrity zomes. Every peer runs them on every op it is asked to hold. Coordinator code is the app's own behaviour, and a modified client can skip it. So this page lists only what integrity validation enforces, what it does not yet enforce, and the work that will close each gap.

It describes `dev`. A PR that changes what validation enforces updates this page in the same PR.

## Words

- **Tombstone.** Nothing on a DHT is deleted. Holochain's `Delete` and `DeleteLink` actions write a tombstone: a signed record telling readers to treat the original as removed. The original stays on every peer that holds it, and in its author's chain.
- **Retire, reject, withdraw, remove.** An update that moves an entry's status on. Unlike a tombstone, it can carry who did it, their grant, and why.
- **Coordinator-only.** A check the honest app makes before writing, which validation does not repeat. It protects members using the app, not the network.

## The intended shape

- **Every op has a rule:** entry creates and updates on both the entry op and the record op, links, and tombstones.
- **Validation is deterministic.** It reads only the op and what the op names, through `must_get_*`. It never uses `get`, `get_links` or the clock.
- **Role acts carry a grant.** An entry written by a role holder names the grant it rests on, and validation checks it.
- **State lives in entries, and status moves forward.** Links are indexes of entries, and only their author tombstones them.
- **Shared things are never tombstoned.** Service types, mediums of exchange, organisations, statuses and grants are retired or rejected by a role holder, by status, never tombstoned by their author or anyone else.
- **The membrane decides who joins.** Agents who are not members never reach the network.

## Dates are the author's

Every action is dated by its author. System validation compares that date with one thing, the previous action on the author's chain (`check_prev_timestamp`), and a peer makes that comparison only when it validates the action as chain activity. So:

- A date in the future is accepted. App validation cannot refuse it: validation has no clock.
- A link dated before the previous action is rejected as chain activity, but the op that puts it under its anchor is accepted, and on a peer that holds that op `get_links` still lists it. The peer that rejects it also blocks the author. That does not take the link down, but it can keep out ops the peer had not yet received from that author.

A bound on dates therefore belongs in the code that reads, which has a clock: a coordinator or the interface leaves out what is dated further ahead than it tolerates. It protects members using the app, not the network, and no read applies one today.

`tests/sweettest/tests/read_premises.rs` pins both points above, the block included, on Holochain 0.7.0, and the order `get_links` returns: oldest first, equal timestamps by `create_link_hash`. Holochain documents no order for a tie, so a read that pages still sorts it itself.

## Known limits on `dev`, and what closes them

| Limit | Effect | Closed by |
|---|---|---|
| `service_types`, `offers`, `requests` and `mediums_of_exchange` validate no link type. In `users_organizations`, six are routed to rules: `UserAgents` and `MyUser` (#473: written only by the User's author on its original create, pointing at the author's own key, never tombstoned); `OrganizationMembers` and `OrganizationCoordinators` (#378: from an organisation to a user, the tag carrying a grant the author holds); `UserUpdates` and `OrganizationUpdates` (#378: from a record's original to an update in its chain, written by that update's author; never tombstoned). Its other six are open | Any agent can write the open links, with any base, any target and up to a kilobyte of tag, including approving a service type or medium of exchange through its status-path link | #400 (#234 phase 1), on the grants stack; the approval link carries the administrator's grant |
| Tombstones of entries are unchecked in most zomes | Any agent can tombstone an approved service type or medium of exchange, another member's listing, or another member's organisation | #400 for listings (only the creator tombstones), service types and mediums of exchange (never tombstoned; retired by status); #406 for organisations (never tombstoned; retired by an entry carrying a coordinator's or administrator's grant). Until then who may delete an organisation is the app's check: from #378, a coordinator of it, or the creator of a proposal never approved, and no network role |
| Status-path links: `EntityStatus` and `AcceptedEntity` are tombstoned by role holders whenever a status moves (`AllStatuses` never is), no rule checks a tombstone of any of the three, and no rule checks who writes an `AllStatuses` link | Any agent can tombstone them, and write an `AllStatuses` link. A tombstoned `AcceptedEntity` link makes the member read as not accepted wherever the tombstone has reached: the inbox drops their messages, and the app refuses their new requests, offers and messages, and messages to them from anyone but an administrator | #400: a decision is a status entry carrying the grant, and the status-path links are never tombstoned |
| A `StatusUpdates` link is checked only for its shape: base and target are both `Status` records | Readers take the newest `StatusUpdates` link as a status's latest revision, so any agent can link a member's status to another `Status` record, and every reader that holds the link shows it as the member's current status | #454 (#234), stacked on #400, beta 1 |
| Membership links are tombstoned when someone leaves or is removed, and a tombstone carries no grant | Any agent can end anyone's membership or coordinator role | #407: membership links are never tombstoned; a `MembershipEnd` names the links it closes and carries the remover's grant (none when members leave themselves), and readers skip closed links |
| After #400: links from a listing to its service types and mediums of exchange, and `UserOrganizations` and `OrganizationContacts`, gain a shape rule but keep an open writer and tombstone rule | A modified client can still write or tombstone them; #400 marks each open in its zome's `links.rs` with the reason (on `dev` they are covered by the "no link type" row above) | #408 (#257) for service types, and the same shape for mediums next; #407 for `UserOrganizations` (the user, or a grant in the tag; never tombstoned); `OrganizationContacts` after alpha 2, since its tag carries text the interface reads |
| A listing's service type is held in links only | A modified client can relink a listing to another service type | #408 (#257) |
| `genesis_self_check` accepts every agent | An applicant joins the network before acceptance, and can write anything the rules above leave open | the membrane proof from the joining service, which also lets each network run its own invite process (`MEMBRANE_MANAGEMENT_OFF_DHT.md`), beta 1 |
| A build without a progenitor key | With the grants stack and no key, validation accepts a root administrator grant from any author; the first-administrator box (`claim_first_administrator`) is only the honest app's gate. The alpha 2 release is keyed with the steward's key (#600), so this holds for test builds only | the device key bound at install by Create Network (#95), with the membrane, beta 1 |
| An update of a `User` is not checked for its author | Any agent can write an update of another member's User and, being that update's author, link it as the latest revision, which readers then show. The app's `update_user` refuses anyone but the User's author | #234 |
| An update link can be written again by the update's author | Readers take the newest `OrganizationUpdates` or `UserUpdates` link as the latest revision. Whoever wrote an earlier revision can link it again and put it back on top, after their role has gone | open; the same reach as a fresh edit on a revoked grant |
| An organisation's creator passes the edit rule at any time | The app lets the creator edit without a grant only until the first approval; validation reads no links and cannot tell. A creator since removed as coordinator, with a modified client, can still write an edit that is valid and link it | open |
| A membership link's grant says who may write it, not when | From #378 an administrator or a steward may write a member or coordinator link for any organisation at any time; the honest app does so only when it approves one. A coordinator link gives no permission by itself: that is the coordinator grant, which `can` reads | none planned: the link is a listing, and permission does not rest on it |
| Revocation is read-side, and believed whoever wrote it | From #377: validation cannot see that a grant has been revoked. An honest client asks `can`, which leaves a revoked grant out; a removed administrator with a modified client can still write a fresh grant resting on their revoked one, or revoke another administrator's grant, and both are valid | removal by a second signature and the founder's key as arbiter, with the stewarding module, beta 1 |
| A tombstone on an administrator roster link is anyone's to write | The roster listing can be emptied by any agent. From #377 no permission is read from it, so the effect is on the listing only | #234; the roster goes when administrators are listed from their grants |
| A timeframe's window is measured from the writing action's own timestamp | The author sets that timestamp. Holochain 0.7's system validation requires only that it is not earlier than the previous action on the author's chain (`check_prev_timestamp`), with no limit ahead. A modified client on a chain dated in the past can write a window that has already ended; one dated ahead can set a window more than 365 days from now, at the cost of every later action on that chain being dated after it | none planned: validation has no clock, and readers show a window's own dates |
| An update's "timeframe unchanged" test reads the version the update names | The client chooses which revision an update replaces. Naming an older revision that held a window now ended lets an edit bring that window back without the window being checked again | none planned: an agreement's window is checked when it is written, and the propose page never starts from a window that has ended |
| An agreement names its listing's original record, not the revision agreed | A listing edited after an agreement shows the other member text they did not agree to; the agreed terms themselves are copied into the agreement and do not change | #399, beta 1 |
| A completion, a review or a cancellation is checked only for its author being one of the two parties | A modified client can complete or review an agreement that was never accepted, or one already cancelled, and can do either more than once. The app refuses all of these before writing (`require_accepted`, and its "already marked done" and "already reviewed" checks); validation holds only "one response per agreement" | beta 1: a completion or a review names the accepting `Response`, and a once-per-party rule reads the author's chain as `responded_before` does |
| A cancellation is accepted at any stage | Either party can cancel an agreement after both have completed and reviewed it, and readers then show it as cancelled. The app offers Cancel only until both parts are done | open: whether a cancellation after both completions is invalid, or a dispute for stewarding, is still to decide |

## Limits that remain once these land

- **A listing posted for an organisation** proves membership by naming a member link. Validation cannot see a later end of that membership, as it cannot see a later revoked grant, so a removed member's earlier listings stay valid; readers and the interface follow the end.
- **A message carries its author's member grant,** and validation cannot see a later revocation of it. A suspended or rejected member with a modified client can keep writing messages the network stores and gossips; no reader shows them, because the inbox drops authors who are not accepted now (`messaging.md` 6.2 and 6.4).
- **Catalogue state is ordered by time.** A service type's or medium's state is its latest decision by timestamp. A reader that has not yet received the newest decision reads the one before, and a decision made on a clock that runs behind loses to the one before it. #400 removes the missed fetch and the tie, not the clock.

## What already holds

- **Exchanges:**
  - each step names the record it answers, and its author must be the party allowed to write it (an agreement's order and count beyond one response per agreement are not checked, see the limits above);
  - records are append-only: no updates, and no tombstones except a member withdrawing their own interest;
  - its links are checked, and tombstones of them are refused.
- **Administration:**
  - every link type but `AllStatuses` has a creation rule, `StatusUpdates` a shape check only (see the limits above);
  - tombstones of `StatusUpdates` and of the grant indexes are refused, while tombstones of the status-path and roster links are open (see the limits above);
  - with the grants stack, every grant is checked back to its root.
- **Role acts outside administration** (#378). Each carries the grant it rests on, held by its author (a creator changing their own listing or proposal carries none: being its author is the permission), and the rule runs on the entry op, the record op and, for an update, the op the original's authorities receive (in `exchanges` nothing is updated, and that refusal runs on all three):
  - a request or an offer is posted on a member grant, and changed by its creator or on an admin grant;
  - a service type or a medium of exchange is created on an admin or a member grant (a member's is a suggestion), and changed on an admin grant;
  - an organisation is changed by its creator, or on a coordinator grant for it, or on an admin grant, and the link that makes the change the latest revision is written by the change's author;
  - an interest and an agreement are written on a member grant.
- **Field rules on every entry type** (lengths, required fields, allowed values) run on the record op as well as the entry op, in all seven integrity zomes.
