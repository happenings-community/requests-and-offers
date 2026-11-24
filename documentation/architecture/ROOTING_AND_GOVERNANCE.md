# Rooting and governing a network

Design for Requests & Offers alpha 3, answering #616. Status: proposed. The root is built in this branch as a spike (`spike/616-founding-quorum`); the read-side rules and the admin layer are designed, not built.

## The problem

Alpha 2 roots each network's chain of grants on one progenitor key in the DNA properties. Whoever holds that key can seat any agent as administrator, as often as they like, and in core one administrator acts alone, including removing the others. One leaked key is a takeover. The same is true of one administrator's key below the root.

We want a network that one person can start, where no single key, stolen or misused, can capture it, and where how it is governed is plain to anyone before they join.

## What the platform gives, and the design rules it implies

Holochain 0.7 facts this design rests on:

- Validation is deterministic and can only check what is present: a record, a signature, an action read by hash, a DNA property. It cannot prove that something is absent anywhere on the network, so it cannot see a revocation or count today's administrators.
- A fork (two actions at one position on an agent's chain) earns a self-proving warrant, and peers block the forking agent. What the fork wrote stays valid, and an agent seated on it with a different key is not blocked.
- An action's timestamp is set by its author. Its position (`action_seq`, `prev_action`) is in its header, readable from the record itself.

Three rules follow:

1. **A rule that limits what a key can give to others rests on signatures, DNA properties or other agents' records, never on the giving key's own chain.** A limit read from that chain (a seal, a counter, a window, "after the founding is done") is routed around by forking it: the fork blocks the giver, but what it gave stays valid.
2. **A rule about an agent's own authority may read that agent's own chain, bound to its position.** Getting round it then needs a fork of that same chain, which blocks the key that would use the authority.
3. **Thresholds come from declared lists, not from counts.** A list states its members and threshold; validation checks that enough named members signed.

## What we will build

### The root: founding keys

The DNA properties name `founding_keys` and a `founding_quorum` of more than half of them. This replaces `progenitor_pubkey`. Founding keys only sign: validation refuses any grant to one. They are meant to stay offline and run no node.

An administrator's first seat is a grant written by the administrator, carrying a quorum of founding keys' signatures over a `FoundingSeat`: the grant body, the network's DNA hash, a fixed purpose and an expiry. Validation accepts it only as the first thing its holder writes, proved from the holder's chain back to genesis: complete, holding only genesis, init's capability writes and one init-complete marker, which comes immediately before the seat. It also checks the expiry, against the seat's own timestamp; its author sets that, so the expiry binds honest software and limits how long signatures given in good faith stay usable, while the seat's position is what stops a replay.

So one stolen founding key seats nobody (1 of 1 aside), and signatures made for another network or another person seat nobody. A removed administrator's replay of their own seat is refused unless they fork their own chain, which Holochain warrants against their own key.

Three declared options:

| Option | Suits | Stolen key | Lost key |
|---|---|---|---|
| Founders' quorum, 2 of 3 or more | community and release networks | seats nobody | survivable (one, or two at 3 of 5) |
| Single kept key (1 of 1) | one person running a core network | can seat a puppet; mitigated by custody | recoverable from the backup |
| Single ephemeral key (1 of 1, deleted after signing) | one person, highest assurance | nothing left to steal | no root ever again; seat a second admin early |

Custody: no single place or person holds enough to use a key. Each founder backs up their own key, encrypted and offline; never several founding keys on one drive. A kept single key is split (a drive and its passphrase with different people, or two of three shares). A kept key also gives authority in a crisis: after a takeover it can sign "this network has moved", which honest apps trust over a puppet.

### The administrators

**Core.** Administrators act alone, and the network declares it (below). Seating and removing administrators runs on an admin list (a cadre): each new list is signed by a majority of the named members of the previous one, the first by the founders. With one administrator, the founders replace a lost or stolen key; with two, a change needs both and the founders break a deadlock; with three or more, rival lists need someone to sign both, which is provable.

**Stewarding module.** Plural acts use one mechanism, the co-signed act: a motion names the act, subject and terms; concurrences point at it by hash; the act cites the motion and enough concurrences. Validation checks, by presence: each signer is a distinct agent, holds a role whose domain covers the act, and is not the subject; the number meets the act's threshold from the DNA properties, which have floors validation enforces. Roles are peers with domains, not a hierarchy; where domains meet, one signer from each.

| Act | Core | With stewarding |
|---|---|---|
| Accept a member, edit service types | 1 admin | 1 admin |
| Seat or remove an admin | admin list majority | admin list majority |
| Lapse, disclosure request | 1 admin | 1 steward |
| Suspend a member | 1 admin | 2 stewards |
| Suspend an admin, remove a steward | 1 admin | 1 steward and 1 admin |
| Seat a steward | 1 admin | admin list majority |

The figures are a draft; the governance side is Anita's.

### What honest apps read

Validation cannot see a revocation or act on a warrant, so two read-side rules complete the design:

- **The latest admin list decides who acts; a cut-off decides which earlier acts stand.** An administrator not on the latest list has no seat, whatever grants they write: a removed administrator granting themselves again on their revoked seat, or a spare key they seated before removal, counts for nothing. When a new list removes someone, its signers record how far that person's chain had reached, by position and action hash. Their acts up to that point stand, since an act is judged at its place on its author's chain; later ones count for nothing, whatever date they carry. A removed holder cannot sign a list, so cannot record a false cut-off; signers with a stale view record an earlier point, which is stricter, at the cost of good-faith acts written in the gap.
- **A warranted agent's grants count for nothing.** A fork is warranted and peers block the forking key, but what the fork wrote stays valid; honest apps read the warrant (`get_agent_activity` returns it) and void that agent's grants. This also covers a replayed seat placed by forking.

### Declared governance and network verification

The governance mode (core or stewarding, and the root option) is a DNA property fixed at genesis, so it is part of the DNA hash. Before joining, the app shows it from the invite, offline, on a pre-approval screen, beside whether hAppenings knows the network (a signed registry the app downloads and checks locally).

Every takeover route leaves self-proving evidence: a fork warrant, founders' signatures on an unexpected seat, a double-signed admin list. The registry gains a "root compromised" state, set when someone presents such evidence. hAppenings checks the evidence without joining the network; nothing is watched.

## Evidence: the spike

This branch builds the root as above: `Authority::Founders`, `FoundingSeat`, the configuration rules, `take_founding_seat`, and the single-key, development-mode and first-administrator routes closed on a founded network.

- Unit tests (`cargo test --lib`): the counting rule (a quorum of distinct founding keys; outside keys, repeats, bad signatures and an overlong list count for nothing); the configuration (half-set, beside a progenitor key, quorum not more than half, a key listed twice); and the counting part of the first-write rule (a gap, a write of the holder's own, a second marker or none). Breaking the counting rule, or any of the three parts of the first-write check, fails them; how actions are sorted for that check is covered by the Sweettests.
- Sweettests, real keys on a network:
  - two of three founders seat Alice; an attacker on a fresh install is refused seven ways: one stolen key, the same key twice, a stolen key plus their own, Alice's signatures on their grant, Alice's grant written by them, signatures made for another network, and the single-key root;
  - expired signatures are refused; a removed administrator's replay of their own seat, still in date and not their first write, is refused;
  - one founding key founds a network of one;
  - a network without founding keys refuses a founders' grant.

Results: unit tests pass locally; the Sweettests are not yet run, and run on the draft PR. The refusal of a grant to a founding key has no Sweettest. Not in the spike: the read-side cut-off and warrant rules above, the admin lists and the co-signed act.

## Limits

- Validation cannot see a revocation or act on a warrant; both are read-side, so a modified client can still write what honest apps then ignore. In a co-signed act it takes enough removed holders acting together to meet the threshold.
- The expiry rests on the author's own timestamp, so a holder who builds their chain by hand can use signatures after it; they still need a fresh chain, with the seat as its first write.
- A founding seat must be the holder's first write, so the app takes it as the first step after install; a write before it, or a reinstall with the same key, means a new key and new signatures.
- Collusion among administrators is a human matter; at a majority threshold it leaves provable evidence.
- A single key, kept or ephemeral, is a single point of theft or loss, which is why the network declares it.

## Open

1. Thresholds per act and their floors (Sacha).
2. Who co-signs, how stewards are chosen, and whether a suspension must cite its evidence (Anita).
3. Roster links for founding seats; the admin-list (cadre) records; the removal cut-off and warrant reading on the read side; the co-signed act on 0.7, starting from the parked `Motion` / `Concurrence` (`park/stewarding-c1`).
4. Which list honest apps follow if two valid lists appear at the same number, while the evidence is dealt with: neither, with the founders deciding, is the candidate.
5. hAppenings' own founding ceremony: who holds the three keys, and where.
6. Release tooling (`progenitor-steward.ts`, `release-manifest.ts`) reads a hApp without a progenitor key as a development build; it must recognise a founded one.

## References

#616, #200, #95, #144, #486. `STEWARDING_MANAGEMENT.md` (branch `docs/stewarding-management`), [`MEMBRANE_MANAGEMENT.md`](MEMBRANE_MANAGEMENT.md), [`validation.md`](validation.md) and [`progenitor.md`](../progenitor.md).
