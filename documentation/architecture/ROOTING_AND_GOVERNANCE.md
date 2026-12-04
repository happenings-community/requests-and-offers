# Rooting and governing a network

Design for Requests & Offers alpha 3, answering #616. Status: proposed. Built in this branch as a spike (`spike/616-founding-quorum`), as evidence for a decision, not for merge:

- the root;
- the admin lists and the list-cited seat;
- organisations on their own lists;
- the read side that decides who holds a seat.

The co-signed act and the stewarding module are designed, not built.

## The problem

Alpha 2 roots each network's chain of grants on one progenitor key in the DNA properties. Whoever holds that key can seat any agent as administrator, as often as they like, and in core one administrator acts alone, including removing the others. One leaked key is a takeover. The same is true of one administrator's key below the root, and of one coordinator's key in an organisation.

We want a network that one person can start, where no single key, stolen or misused, can capture it or an organisation in it, and where how it is governed is plain to anyone before they join.

## What the platform gives, and the design rules it implies

This design rests on these Holochain 0.7 facts:

- **Validation is deterministic and can only check what is present:** a record, a signature, an action read by hash, a DNA property. It cannot prove that something is absent anywhere on the network, so it cannot see a revocation, read a link, or count today's administrators.
- **An agent's chain can fork in two ways, and what the fork wrote stays valid in both.**
  - A branch from an earlier record (two actions with the same previous action) earns a self-proving warrant, and peers block the forking agent.
  - A second chain started from genesis with the same key shares no earlier record, so Holochain does not warrant it (none appeared in our runs). But `get_agent_activity` reports the agent's chain as forked, since two actions share a position.
- **A node takes an agent's chain head from everything it holds.** In our runs, an install that had received the agent's existing chain could not write (`HeadMoved`). So a second chain is made offline, then brought online.
- **An action's timestamp is set by its author.** Its position (`action_seq`, `prev_action`) is in its header, readable from the record itself.

Four rules follow:

1. **A rule that limits what a key can give to others rests on signatures, DNA properties or other agents' records, never on the giving key's own chain.** A limit read from that chain (a seal, a counter, a window, "after the founding is done") can be routed around by forking it: the fork blocks the giver, but what it gave stays valid.
2. **A rule about an agent's own authority may read that agent's own chain, bound to its position.** Getting round it then needs a fork of that same chain, which blocks the key that would use the authority.
3. **Thresholds come from declared lists, not from counts.** A list states its members, and validation checks that enough of them signed.
4. **What validation cannot see, honest readers decide.** A modified client can still write a record that validation accepts. Honest apps then pass over it, by rules every reader applies the same way.

## What the spike builds

### The root: founding keys

The DNA properties name `founding_keys` and a `founding_quorum` of more than half of them. This replaces `progenitor_pubkey` on a founded network, where the single-key root, the development-mode root and the first-administrator box are closed.

Founding keys only sign. They hold no seat, write no chain, and are meant to stay offline. What they sign is list 0, and any later list they choose to settle.

So one stolen founding key seats nobody (1 of 1 aside), and signatures made for another network seat nobody. A network declares one of three options:

| Option | Suits | Stolen key | Lost key |
|---|---|---|---|
| Founders' quorum, 2 of 3 or more | community and release networks | seats nobody | survivable (one, or two at 3 of 5) |
| Single kept key (1 of 1) | one person running a core network | can seat a puppet; mitigated by custody | recoverable from the backup |
| Single ephemeral key (1 of 1, deleted after signing) | one person, highest assurance | nothing left to steal | no list can be settled again |

**Custody:** no single place or person holds enough to use a key.
- Each founder backs up their own key, encrypted and offline, and several founding keys never share a drive.
- A kept single key is split: a drive and its passphrase with different people, or two of three shares.
- The founders' signing tool never holds a list that has its quorum but is not published. The signature that completes the quorum also publishes the list, in one step.

### Admin lists, and the seat that cites one

**Who holds a role is a signed list, and the holder takes the seat themselves.**

- **List 0** is signed by the founders' quorum. Each later list names the list it follows and is signed by a majority of that list's members, or by the founders.
- **Each member a list drops carries a cut-off:** how far that person's chain had reached, by position and action hash, as its signers saw it.
- **Every list carries a scope:** the network, or one organisation. The scope is signed and is part of the list's content.
- **A list holds 1 to 255 members.**
- **A seat is a grant the holder writes,** citing a list that names them (`Authority::List`, through `take_seat`). Validation checks:
  - that the author is the holder;
  - that the cited record is a list of the grant's scope;
  - that the role is the list's role;
  - that the list names the holder.

  The list is the invitation; the seat is the acceptance.
- **On a founded network, administrators are seated this way and no other.** Granting an administrator, or revoking one, by any other route is refused (`AdminSeatedByList`, `AdminRemovedByList`). A seat ends only when a later list leaves its holder off.

**With one administrator,** the founders replace a lost or stolen key. **With two,** a change needs both, and the founders break a deadlock. **With three or more,** rival lists need someone to sign both, which is provable.

### Organisations on their own lists

An organisation's coordinators sit on the organisation's own lists, under the same rules.

- **The claim.** Creating an organisation on a founded network is a claim to represent it. Its create carries the organisation's own `founding_keys` and `founding_quorum` (1 of 1 for a single operator, declared).
  - The keys may not include the creator's agent key, and an edit cannot change them (`FoundingKeysFixed`).
  - They sign the organisation's list 0 and settle forks in its lines, and nothing else.
  - Administrators' approval checks the claim and writes nothing for the organisation.
- **Acceptance.** Seats on an organisation's lists count only once the organisation is accepted, and an acceptance counts only as an act that stands.
- **Administrators moderate organisations with lists; they do not coordinate them.**
  - Only the organisation's lists seat or remove its coordinators (`CoordinatorSeatedByList`).
  - An administrator's grant does not cover editing it or changing its people (`check_coordinate`).
  - Administrators keep status moderation, alone and declared.
  - An organisation that wants an administrator's help names them on its next list.
- **What its readers show.** Validation can't see acceptance or the lists, so it lets a creator edit without a grant at any time, and lets any coordinator grant carry an edit. For an organisation with lists, readers show only the edits that stand:
  - An acceptance names the record it approved, which validation checks is the organisation's own.
  - After acceptance, an edit without a grant counts only if it is that record.
  - An edit carrying a grant counts only if it stands on that grant.
- **Unfounded development and test networks** keep today's coordinator grants.

### What honest apps read

Validation cannot see a revocation, a later list or a fork. So the readers decide who holds a seat and which acts stand. Each reader applies these rules for itself:

- **The line.** A reader follows a scope's lists from list 0, each list naming the one it follows.
  - Where two valid lists follow the same list, the line is contested: only a list the founders signed settles it, and the founders' list wins at its level.
  - A reader follows at most 128 lists and fails closed past that: administration stops, and nobody gains it.
- **A seat counts** only while all of these hold:
  - the latest list names its holder;
  - no list on the line has dropped them;
  - their chain is sound (`chain_standing`: no fork reported, no warrant);
  - the seat cites a list on the line.
- **An act stands** if either:
  - its author holds a seat in its scope; or
  - the act lies at or before every cut-off recorded for its author.

  While the line is contested, it must stand on every side. A removed administrator granting themselves again on their revoked seat, or a spare key they seated before removal, counts for nothing.
- **Unseated, and why:** `named_but_unseated` reports who a scope's latest list names but who holds no seat, and why: never took the seat, dropped earlier, chain not sound, or the organisation not yet accepted. The screen for drafting the next list needs this, since someone who never takes their seat still counts towards that list's majority.

### How each attack is stopped

```mermaid
flowchart LR
  A1[One stolen founding key] --> V
  A2[Signatures made for another network] --> V
  A3[One administrator seats or removes another by grant] --> V
  A4[An administrator edits an organisation with lists] --> V
  A5[A fork from an earlier record] --> W
  A6[A second chain with the same key] --> R
  A7[A dropped holder acts again] --> R
  A8[A creator edits after acceptance] --> R
  W --> R
  V{{Validation: every peer refuses}}
  W{{Warrant: peers block the forker}}
  R{{Read side: honest readers pass over it}}
```

Every line is shown by the spike's Sweettests.

### The stewarding module (designed, not built)

**Lists for standing power, co-signing for acts on a person.** Who holds a role, and for how long, is a list. A judgement about one person in one case is a co-signed act:

- a motion names the act, its subject and its terms;
- concurrences point at the motion by hash;
- the act cites the motion and enough concurrences.

Validation checks, by presence:
- each signer is a distinct agent;
- each holds a role whose domain covers the act;
- none is the act's subject;
- the number meets the act's threshold.

Roles are peers with domains, not a hierarchy; where domains meet, one signer from each.

| Act | Core | With stewarding |
|---|---|---|
| Accept a member, edit service types | 1 admin | 1 admin |
| Seat or remove an admin | admin list majority | admin list majority |
| Seat a steward | 1 admin | the administrators' list majority, on a stewards' list |
| Lapse, disclosure request | 1 admin | 1 steward |
| Suspend a member | 1 admin | 2 stewards |
| Suspend an admin, remove a steward | 1 admin | 1 steward and 1 admin |

The figures are a draft; the governance side is Anita's.

### Declared governance and network verification

The governance mode (core or stewarding, and the root option) is a DNA property fixed at genesis, so it is part of the DNA hash. Before joining, the app shows it from the invite, offline, on a pre-approval screen. Beside it the app shows whether hAppenings knows the network, from a signed registry it downloads and checks locally.

Every takeover route leaves self-proving evidence:
- a fork warrant;
- founders' signatures on an unexpected list;
- a list someone signed on both sides of a contest.

The registry gains a "root compromised" state, set when someone presents such evidence. hAppenings checks the evidence without joining the network; nothing is watched.

## The other option, for comparison

The lists are not the only answer. A simpler, more Holochain-native design is:
- a founders' quorum as the root;
- revocations that honest apps honour;
- warrants and blocking for forks;
- migration to a new network as the last resort.

It is less code and fewer read-side rules. Its weakness is that removal is a revocation, which validation can't see: a removed administrator's later grants are refused only by honest readers, and nothing bounds which of their earlier acts stand. The lists add that bound, the cut-off, and they make thresholds declarable. They cost:
- a read of the line on every permission check;
- a founder quorum that must be reachable to settle a fork;
- a new key for anyone who returns after being dropped.

This spike is evidence of how far a read-side roster gets, what it costs, and its limits, for that decision.

## Limits

- **Validation cannot see a revocation, a later list or a fork.** All three are read-side, so a modified client can still write what honest apps then pass over. In a co-signed act it takes enough removed holders acting together to meet the threshold.
- **While a line is contested, nobody holds a seat in that scope, so nobody can be removed.** Only the founders settle it. Founders who sign both sides leave it contested for good.
- **A held-back founders' list** (signed but not yet published) can still overtake the line. This is answered by custody, not by a mechanism, since the network has no order that tells a held-back signature from a prompt one.
- **A dropped key stays dropped,** so a returning administrator or coordinator needs a new key.
- **List 0 records no cut-offs,** so an administrator left off it loses every grant they made before it.
- **Revoking an earlier grant in a chain is not checked** when a permission is read (unchanged from `dev`).
- **Acceptance can lapse.** If the accepting administrator is later dropped with a cut-off before the acceptance, or their chain reads as forked, the organisation stops counting as accepted until another administrator accepts it.
- **An honest member moving to a new machine is caught by the same fork rules.** In Holochain 0.7.0, `restore_from_dht` still runs genesis, so restoring with only their key starts a second chain. That chain cannot write if it receives their old chain first, and reads as forked if it writes before. A copy of their app data older than their last write, once written to, is warranted, and they are blocked. Until Holochain restores chains from the network, a backup has to be the whole, current app data, and an older copy must never be written to.
- **Collusion among administrators is a human matter.** At a majority threshold it leaves provable evidence.
- **A single key, kept or ephemeral, is a single point of theft or loss,** which is why the network declares it.

## Open

1. Whether the admin lists are worth carrying, against the simpler option (Sacha).
2. Thresholds per act and their floors (Sacha).
3. Who co-signs, how stewards are chosen, and whether a suspension must cite its evidence (Anita).
4. Founder succession: the founders' quorum naming successor founders through a chain of founder lists; or a side signed by two-thirds of the last agreed list settling a fork (not proven).
5. Consent for roles seated by grant (stewards, members): an invitation, then the holder's own grant (the organisation roles issue).
6. hAppenings' own founding ceremony: who holds the three keys, and where.
7. Release tooling (`progenitor-steward.ts`, `release-manifest.ts`) reads a hApp without a progenitor key as a development build; it must recognise a founded one.
8. Back up and restore: one process for every member and every role, in onboarding, that never forks a chain; and how a new DNA version (#144) carries the lists across.

## References

#616, #200, #95, #144, #486. `STEWARDING_MANAGEMENT.md` (branch `docs/stewarding-management`), [`MEMBRANE_MANAGEMENT.md`](MEMBRANE_MANAGEMENT.md), [`validation.md`](validation.md) and [`progenitor.md`](../progenitor.md).
