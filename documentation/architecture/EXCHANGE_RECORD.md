# Exchange Record: The Interim Half

**Status:** frame-check draft (v0.2), for endorse-or-redirect, not a build spec
**Companion:** `documentation/requirements/post-mvp/exchange-process.md` (the hREA-first design this precedes)
**Related:** #90 (hREA exchange process, beta.1), #190 (mutual consent on commitments), #51 and #219 (notifications, alpha.2), #184 (chain-root rule), #234 (link validation routing)

---

## 1. Why now

The bulletin board pivot (`ab462063`) left R&O able to show a listing and the member's contact details, and nothing else. Two members can find each other and talk; the app has no record that they agreed anything or did anything. Alpha testers are being asked to make exchanges, and the product owner needs the release to record them. Messaging is alpha.2 and the hREA process is beta.1, so this is the smallest thing that records an exchange before either exists.

## 2. What it is, and is not

It is the coordination layer: who responded to which listing, what the two of them agreed, whether each did their part, what each thought of it. Negotiation happens in a conversation where the network has messaging; where it has none, off-app, by whatever means the two people choose, using the contact details the profile already exposes (#220). The record starts when they have agreed.

It is not an hREA agreement, a message thread, a dispute process, or a settlement. Each of those is a later layer that describes or extends this record; section 9 shows how.

## 3. The flow

1. B reads A's listing and marks interest. A sees B on the listing and on My Listings.
2. A and B agree what to exchange: in a conversation where the network has messaging, otherwise off-app.
3. Either of them writes the agreement, naming the other. Its terms come only from published listings (below), never typed in. The other sees it on their dashboard, and in their conversation with the proposer where there is messaging.
4. The other accepts or declines.
5. Each party, when their part is done, marks it done.
6. Each party, optionally, reviews.

Either party may cancel after step 3. Nothing in the flow requires both to be online at once.

### What the medium of exchange frames

The medium is the type of exchange, not the exchange itself. It decides what flows back, and how that is named.

| Medium | What flows back | How it is named | If nothing suits |
|---|---|---|---|
| Service Exchange | A service from the other side | Chosen from their active offers | "None of these — get in touch" opens the conversation with them where there is messaging, and their contact details where there is not, so the proposer can ask about another skill they could list, or suggest a different medium. Nothing can be sent until a service is named. |
| Free/Pay it Forward | Nothing | — | — |
| A currency (HoloFuel) | An amount | Not yet carried: no listing publishes an amount, and nothing is typed in (#307) | — |
| Let's Discuss | — | — | Not a medium. Discussing is messaging, from alpha.2. |

Alpha.1 has no Let's Discuss medium, but it does have a way to ask to discuss: inside Service Exchange, where declining what is on offer opens the contact modal rather than a dead end. A request naming Service Exchange also needs an active offer behind it before it can be published — a Service Exchange names a real offer on both sides.

Let's Discuss was removed after design review found it being used as a chat channel through the terms box, and because an agreement whose medium is Let's Discuss records only that the parties would settle it somewhere else, with the ledger holding a placeholder.

**Every term comes from something already published** (Sam, 4 October; from alpha.2). What is provided is the listing's service type; how much is the listing's time estimate, as written, which a request or an offer can publish (#380; an estimate of zero gives no quantity); what comes back is the medium, with the listing's amount when it is in that medium, and for a Service Exchange one of the other side's active offers. When starts from the listing's timeframe while it can still be met. The free-text terms box is gone and `terms` is written empty. To change a term, a member changes the listing or publishes a new one, so the honest app always takes an agreement's terms from the listing it came from.
Validation does not compare them: it checks that the medium is not empty, not that the listing accepts it, and an agreement names the listing's original record, not the revision agreed (#399).
A listing publishes its hours, its amount and its timeframe since #380, which closes #307; the form inputs for the amount and the timeframe follow.

## 4. Entry types

All six are append-only. Nothing is edited; state is read from what exists (section 6).

| Entry | Author | Fields |
|---|---|---|
| Interest | B | listing (original action hash) |
| Agreement | A or B | listing, listing type, interest (the Interest this settles), counterparty, provider, receiver, primary term, reciprocal term, medium, terms (text), delivery timeframe (a preset or a window of dates, #380) |
| Response | the other party | agreement, accepted (bool), note (text) |
| Completion | provider or receiver | agreement |
| Review | provider or receiver | agreement, rating (0 to 5), on time (bool), as agreed (bool), comment (text) |
| Cancellation | provider or receiver | agreement, note (text) |

`provider` and `receiver` are the two parties as user hashes, assigned from the listing type: an offer's author provides, a request's author receives. `interest` is the Interest the agreement settles; every agreement follows an interest, whichever party writes it up. Terms follow the design system's `ExchangeTerm` exactly: action (transfer), direction, resource conforms to, resource kind (service, currency, gift, tbd), optional quantity. The medium is the frame the reciprocal term is read through and is never itself a term.

Party names, locations and avatars are read from profiles at display time. The entries hold hashes only.

## 5. Links

| Link | Base | Target |
|---|---|---|
| ListingInterests | listing | Interest |
| UserInterests | B | Interest |
| ListingAgreements | listing | Agreement |
| UserAgreements | A, and separately B | Agreement |
| AgreementResponses | Agreement | Response |
| AgreementCompletions | Agreement | Completion |
| AgreementReviews | Agreement | Review |
| AgreementCancellations | Agreement | Cancellation |
| AgreementCounters | Agreement | the counter Agreement that answers it (#333) |

A dashboard is `UserAgreements` from the viewer's own hash. A listing's interested members are `ListingInterests` from the listing. Everything about one exchange is the agreement and its four child link types.

## 6. Derived states

The design system's `ExchangeStatus` has nine values. Seven derive from which entries exist; two are decisions.

| State | Read as |
|---|---|
| proposed | Agreement, no Response |
| agreed | Response with accepted true, no Completion |
| one-side-done | Completion by one party only |
| complete | Completion by both |
| reviewed | Review by both |
| declined | Response with accepted false |
| cancelled | Cancellation by either |

**in-progress** collapses into agreed: nothing happens between agreeing and completing that either party records, so no entry can produce it. The detail screen labels agreed as underway.

**disputed** is out of scope: it is the stewarding case in `post-mvp-dispute-resolution.md` and belongs in beta.1 with the rest of stewarding. The GitBook rule stands in the interim: concerns go to the administrator.

```mermaid
stateDiagram-v2
    direction LR
    [*] --> Proposed : Interest, then Agreement
    Proposed --> Agreed : Response, accepted
    Proposed --> Declined : Response, declined
    Proposed --> Withdrawn : Cancellation
    Agreed --> OneSideDone : Completion by either party
    Agreed --> Cancelled : Cancellation
    OneSideDone --> Complete : Completion by the other
    OneSideDone --> Cancelled : Cancellation
    Complete --> Reviewed : Review by both
    Declined --> [*]
    Withdrawn --> [*]
    Cancelled --> [*]
    Reviewed --> [*]
```

Every arrow is one append-only entry; no state is stored. Withdrawn and Cancelled are the same `Cancellation` entry, told apart by whether a `Response` exists. A counter is a declining `Response` followed, as the very next action on the same chain, by a new `Agreement` whose `counters` names the proposal it answers and that decline; an `AgreementCounters` link from the answered proposal lets the rounds be read forwards (#333). Whose turn it is falls out of the same reading: the counterparty at Proposed, whoever has not marked their part done at Agreed and at OneSideDone, whoever has not reviewed at Complete.

## 7. Integrity rules

Routed in the integrity zome's `validate`, every op, from the first commit, per #234.

- An Agreement points at an Interest whose listing is the Agreement's listing. The Agreement's author is either the listing's author or the Interest's author, and the counterparty is the other. Validation reads both records with `must_get_valid_record`, which is deterministic where a link read is not.
- A Response's author is the Agreement's counterparty.
- A Completion, Review or Cancellation's author is the Agreement's provider or receiver.
- One Response per Agreement.
- Not yet a rule: that a Completion or a Review follows an accepted Agreement, and that each party writes at most one of each.
  Validation checks only that the author is a party; the coordinator's guards refuse the rest, so a modified client can still write them (beta 1, `architecture/validation.md`).
- One live Interest per member per listing; a withdrawn one does not count.
- A counter (an Agreement with `counters` set) is written by the countered proposal's counterparty, as the next action after their declining Response to it. It keeps the listing, the interest, the parties, the medium, the terms text and both services, and changes only a quantity or the timeframe, a timeframe compared as a value. A quantity on both sides keeps its unit, so a counter can turn 2 hours into 3 hours but not into 2 days; adding a quantity where there was none, or removing one, is a change of quantity. Amounts are decimal strings compared as numbers, so `"1.5"` and `"1.50"` are the same amount and re-spelling one is not a change. An `AgreementCounters` link is written by the counter's author, from the proposal the counter names (#333).
- Every listing, interest and agreement hash an entry refers to is a Create, and every link base is a Create.

A write that breaks a rule above fails validation on every peer and never lands.
The coordinator guards are the same rules applied earlier, for a better error, and the integrity rules are what make them true.
The guards for what is not yet a rule (an accepted agreement before a completion or a review, and one of each per party) protect only members running the app as published.

## 8. Chain-root rule

Every client-supplied hash, listing or agreement, is resolved to its Create before a guard reads it or a link anchors on it, per #184. These are writes, so the resolve is the propagating `find_original_action_hash(...)?`, per #212 and #236: a failed resolution refuses the call rather than anchoring a link where nothing reads.

## 9. hREA mapping

The companion design's table, with this record's entries beside it. Each row is a description of an entry that already exists, not a migration of it.

| This record | hREA entity (companion design) |
|---|---|
| Agreement | Agreement, plus a Commitment per term |
| Response, accepted | the Commitments become binding |
| Completion, per party | EconomicEvent, one per party |
| each Completion | its EconomicEvent fulfills that side's Commitment (`fulfills` on the event, hREA's form of a Fulfillment) and realizes the Agreement (`realizationOf`) |
| Cancellation, after acceptance | each Commitment not yet finished is marked finished; with no fulfilling event, that reads as ended unfulfilled. Decline and withdrawal come before acceptance, when hREA holds nothing for the exchange |
| Review | custom review zome, as the companion design has it |
| primary and reciprocal terms | Intent pair on the Proposal |

When #90 lands, the mapping runs over existing agreements and new ones are written both ways. Nothing here is replaced.

### Decided for alpha 2 (#250)

- **No migration.** Alpha 2 changes the DNA hash and resets the network, so no exchange from alpha 1 crosses into it. Every exchange on the alpha 2 network is written to this record, and mirrored into hREA when it is accepted, best effort: the interface writes the mirror, and skips it while the two members have no hREA agents yet (#255). There is nothing to move.
- **This record stays, and hREA is layered over it.** The `exchanges` zome is the validated, append-only record of who agreed what:
  - who may answer a proposal, and only once (#343);
  - how a counter chains to the proposal it answers (#343);
  - that nothing is updated.

  hREA's zomes do not enforce R&O's rules, and under the module contract (#249) the core has to work with hREA absent. So hREA describes this record in Valueflows terms, and does not replace it. This retires an earlier note on #250 (11 September), which spoke of retiring the interim record once hREA carried the lifecycle.
- **hREA does not ask for both parties' consent, measured (#190).** Against the pinned `happ-0.5.0-beta.1`, one member alone can write a Commitment or an EconomicEvent that names the other as provider, write both halves of an exchange, and mark finished or delete a Commitment the other wrote. The other member's node accepts each of these. So a mirrored entry is a description by whoever wrote it, and only the `exchanges` record shows that both agreed. The cases are in `tests/sweettest/tests/hrea_consent.rs`.
- **An agreement's mirror is found again after a reload.** The store's map from an R&O agreement hash to its hREA Agreement and Commitments is held in memory, so on a miss it reads hREA itself: the Agreement whose note is the R&O hash, and its Commitments by `clauseOf`, the primary one provided by the provider (`agreementRefsFromHrea`). A completion after a reload therefore still names its Agreement (`realizationOf`) and marks its Commitment finished, and an acceptance mirrored before a reload is not mirrored twice.
- **Still open, and not a migration:** writing the hREA mirror later for a record whose mirror write failed (reconcile-at-boot, named in #255). It has a known hazard. The mapping tables are held in memory only, so reconciling before the note-derived mappings load would mint duplicate proposals into an append-only ledger. It stays its own piece of work.

## 10. Screens

The design system has the six: exchanges, detail, proposal, confirm, complete, review. The proposal opens from the listing, from an interest on it, or, where the network has messaging, from the Create a proposal picker in a conversation. Where it was opened decides where sending it leads: back to that conversation, or to the exchange's own page. A listing has an "interested" action for readers and, for its author, the list of who is interested with a "propose" beside each name.

## 11. Notifications

Pull. B's dashboard reads `UserAgreements`; A's listing reads `ListingInterests`. When #51 lands, each write sends a remote signal carrying the hash as a nudge. Signals are best-effort and unstored, so nothing that matters ever travels in one; the link is the record and the signal is a doorbell.

## 12. Considered and not taken

**Countersigning, now.** Holochain can commit one entry to both chains at once with both signatures, the literal form of "both sign". It needs both agents to accept a preflight inside a window of seconds to minutes and then commit; if one has stepped away the session fails and the app has to say so and fall back. Presence inferred from pings is a guess the session then tests the hard way. Agreement plus Response derives to the same state with each signature on its author's own chain and nobody waiting. When presence is real, alpha.2's signals, a countersigned Agreement becomes a fast path for the case where both are there, and derives to the same state with the same hREA mapping; nothing here has to move to admit it. #190 is where that decision sits.

**The removed zome (`ab462063~1`), read rather than remembered.** It was in-app negotiation without messaging: B's response carried the terms, A approved or rejected it through a separate status entry with a reason, and an agreement was minted from the approved response. The agreement held a mutable status and two mutable completion flags, on status-path links that rotated as it moved; twenty-five externs, four update-chain link types. Its integrity `validate` handled `StoreEntry` and `StoreRecord` only, the same gap as #234. Reused from it: the Cargo and DNA wiring; `external_calls.rs`, with its listing lookup taking the listing type so a cross-zome error propagates instead of reading as absence; the review shape. Not reused: the response that carries terms, the status entry, the mutable agreement, the status paths, and the update chains for state.

**A status field.** Every bug this month came from a mutable field or a mutable link standing in for state that should have been read. State here is derived and nothing is edited.

## 13. Acceptance

- Sweettest: the full lifecycle as one story; decline; cancel; each integrity rule refused at its site; a revision hash tolerated at each write.
- Full sweettest suite green in one run on the commit.
- Store and page unit tests; one e2e lifecycle spec for the side the harness can drive.
- No file outside the two new zomes, `dna.yaml`, and the new UI is changed.

## 14. Milestone

Proposed for alpha.1 (#248), and the decision is the reviewer's by merging or not. The case: the product owner requires the release to record exchanges, and the change is excluded by not merging, with nothing to unwind.

It is mostly new, but it does not touch nothing. Besides the new zome pair and its UI it modifies twelve existing files: `NavBar.svelte`, `NavDropdown.svelte`, `MenuDrawer.svelte`, `ContactModal.svelte`, the offer and request detail pages, `types/ui.ts`, `types/holochain.ts`, `errors/error-contexts.ts`, `errors/index.ts`, `utils/mocks.ts`, and both DNA manifests. The manifest change moves the DNA hash; breaking the DNA is accepted through v0.6.0 and migration is a v0.7.0 feature under #144, and alpha.1 has already moved the hash independently of this change.

The listing pages are where the interim first contact lands: `ListingInterest.svelte` replaces `ContactButton`, because alpha.1 has no messaging and registering interest is how first contact happens. Both surfaces stay when the conversations module arrives in alpha.2; the interest button does not retract to being only an interest button.

A Service Exchange names a real offer on both sides. The return service is chosen from the reciprocal giver's active offers, with no free-text alternative, because an intent with no ResourceSpecification behind it cannot be mirrored to hREA.
