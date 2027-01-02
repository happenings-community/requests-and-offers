# Foldkit-derived design proposals for the Requests and Offers frontend

Eleven documents: one unified design, seven proposal designs (with proposal 4 split in two), an implementation plan, and a mapping onto the committed pipeline.
Derived from the Foldkit comparison note and revised against research verified on 2026-08-22.
Re-baselined on 2026-11-20 at `f5c799ad`, the head of `origin/dev` after #380.
Brought up to date on 2026-11-30 at `fb7092e8`, the head of `origin/dev` after #623: what landed, what is open, the decisions of 30 November, and the counts re-measured.
Brought up to date on 2027-01-02 at `711f26fa`, the head of `origin/dev` after #694: the Phase 0 stack and the first Phase 1 slices landed, the counts re-measured, and the work that now overlaps the programme named.

## Framing

Foldkit is not a migration target today, and the reason has changed since the first revision.
The first revision found an exact pin: Foldkit's `peerDependencies` carried `effect: 4.0.0-rc.109`, while `effect@latest` on npm was 3.22.1 and `ui/package.json` declared `effect: ^3.14.18`.
That pin is gone.
`effect@latest` is now 4.1.4 and `foldkit` 0.171.0 peers `effect: ~4.1.0`, so the dependency stops blocking adoption once the app is on Effect 4 (see § Decisions of 20 November).
The two architectural refusals in [00](00-unified-refactoring-design.md) do not depend on the Effect version and still stand: a single Model does not code-split by route, and Foldkit's virtual DOM ran 2x behind optimised Svelte in Foldkit's own TodoMVC benchmark.
What follows still borrows ideas, never code, until the beta 1 spike reports.

## The set

| # | Document | Status | Depends on |
|---|---|---|---|
| 0 | [Unified refactoring design](00-unified-refactoring-design.md) | Proposed | keystone, read first |
| 1 | [Application runtime](01-application-runtime.md) | Proposed | none |
| 2 | [Store coordination module](02-store-coordination.md) | Proposed | 7 (the event log lands first, per 00 and 08) |
| 3 | [Store import boundary](03-store-import-boundary.md) | Proposed | 2 |
| 4a | [Entity lifecycle states](04a-entity-lifecycle-states.md) | Proposed | none |
| 4b | [DHT validation status](04b-dht-validation-status.md) | Speculative, gated on a Sweettest experiment | 4a, 5 |
| 5 | [Conductor signals](05-conductor-signals.md) | Proposed | 2 |
| 6 | [Pure state modules](06-pure-state-modules.md) | Proposed | 4a |
| 7 | [Development message log](07-development-message-log.md) | Proposed | 2 |
| 8 | [Implementation plan](08-implementation-plan.md) | Proposed | 0 |
| 9 | [Pipeline alignment](09-pipeline-alignment.md) | Proposed | 0, 8 |

Proposal 4 from the original note is split.
Its lifecycle half is ordinary work with a clear payoff.
Its `DhtStatus` half rests on an assumption the network does not support, and is filed separately as speculative.

Proposal 1 is likewise split by its own history.
Its task-runner half is scheduled.
Its application-runtime half is deferred: this repository built that abstraction in 2025 and reverted it in `e31c0324`.
The maintainer's position is that the attempt failed and is worth retrying later on a more mature codebase, so [01](01-application-runtime.md) records three checkable conditions for reopening it rather than leaving it open indefinitely.
The question is re-decided at PR 3.1, when the signal subscription is built and a concrete need is in hand.

## Where to start reading

[00-unified-refactoring-design.md](00-unified-refactoring-design.md) states the single thesis the seven share, the target architecture, the nine invariants, and what deliberately does not change.
[08-implementation-plan.md](08-implementation-plan.md) sequences the work into five phases with gates and pull-request titles, maps the phases onto the v0.6.0 releases, and opens with the status of every pull request on 30 November.
The numbered documents are the detail behind each landing point.

## Order

Phase 0 (7, then 1's task runner), Phase 1 (2, then 3), Phase 2 (4a per domain, Service Types first), Phase 3 (5), Phase 4 (6, then 1's runtime).
4b is deferred rather than scheduled.

This inverts the original note's ordering in one place: the development message log moves from last and opportunistic to first, because it costs half a week, carries no production risk, and instruments every phase after it.
Roughly 13 weeks in total at ten hours a week, of which the first 4.7 deliver five of the nine invariants (1, 2, 3, 4 and 7, the five that [08](08-implementation-plan.md)'s Phase 1 stopping point lists and its gates check).
Earlier revisions said "six of the eight" and "4.5 weeks"; both disagreed with the plan's own headings (4.7 weeks) and its stopping point (five invariants).
Counting `runEffect` in invariant 2 makes Phase 0 larger than its 2.1 weeks, by an estimate not yet re-cut (see [08](08-implementation-plan.md) § Calibration).

On 2 January 2027 the Phase 0 stack (#545 to #550) is on `dev`, merged on 16 December, and so are PRs 1.1, 1.6 and 1.7 of Phase 1 ([08](08-implementation-plan.md) § Status on 2 January 2027).
Neither phase is finished and neither gate passes.
The work is tracked by #627 (Phase 0), #628 (Phase 1), #629 (PR 3.2) and #630 (Foldkit spike); #202 is the pull request that added these documents, merged on 7 September.

## The claim, in one line

The step up is not in abstraction level.
It is that nine architectural rules become checkable by lint, grep or a test, so the architecture stops depending on whoever remembers it.
The checks arrive as a test, `ui/tests/unit/seam/invariants.test.ts`, which is a ratchet: each count is pinned to its ceiling and may only go down, and the ceiling falls with each converted file, in the same pull request.
It replaces the `ui/scripts/check-invariants.sh` that earlier revisions planned, because CI's lint step is non-blocking and its unit step blocks merges.
How many of the nine a machine enforces is the honest progress metric for the programme.
Invariant 9, plain data across effect boundaries, was added on 25 November 2026 after a desktop-only bug (#621), and holds for zome calls from the day it was written.

## Decisions of 20 November 2026

Soushi took these on 20 November 2026, before the alpha 2 freeze.
Each is recorded where the plan carries it; this section is the index.

| Decision | What it means for the plan | Where it lands |
|---|---|---|
| **The programme lands as one stack of incremental refactoring pull requests, merged one at a time.** | Each pull request improves the code as it stands and tends toward Phase 0; only what is ready merges, and the rest rides on. #538 to #543 landed that way, and #545 to #550 continued the stack | [08](08-implementation-plan.md) § Status on 2 January 2027 |
| **Before the freeze, only the slices that run no code a member sees.** | The re-baselined docs (#538), the ratchet (#539) and the deleted glue module (#540) went in before the freeze, with the two dead-code deletions (#542, #543). The event log waited: it is runtime code, and SvelteKit 3 would rewrite it | [08](08-implementation-plan.md) § Phase map |
| **Platform move.** Beta 1 upgrades the app to Effect 4 and SvelteKit 3, Kit first | Three steps: U1 Vite 8 on SvelteKit 2, U2 SvelteKit 3, U3 Effect 4. Any slice that writes Effect code lands after U3 and is written once. Coordination (Phase 1) is plain TypeScript over the bus and runs alongside the upgrade. #303 and #228 are never in flight together | [08](08-implementation-plan.md) § Phase map |
| **Phase map.** Beta 1 is the upgrade, Phases 0 and 1, and Phase 3's observation step (PR 3.2) | Phase 2, the rest of Phase 3 and any remote-signal work go in the final (0.6.0). Phase 4 comes after 0.6.0 | [08](08-implementation-plan.md) § Phase map and § Fit with the release train |
| **Invariant 2 counts `runEffect`, enforced as a ratchet test.** | `runEffect` is `E.runPromise` under another name. The check widens to it and lands now as a ceiling that may only fall, as a unit test, not as the bash script | [00](00-unified-refactoring-design.md) § Invariants, [08](08-implementation-plan.md) Phase 0 |
| **The application runtime stays deferred** on the three conditions [01](01-application-runtime.md) records, and is re-decided at PR 3.1 | `HolochainClientService.onZomeSignal` already owns the one signal listener, so the likeliest reason for a runtime is met by a narrow owner | [01](01-application-runtime.md), [08](08-implementation-plan.md) § Deferred |
| **4b is gated on a Sweettest experiment.** | Whether `get_details` can return a record still pending validation, and what it reports, is answered before any design work on 4b | [04b](04b-dht-validation-status.md), [08](08-implementation-plan.md) § Deferred |
| **A change on one agent reaches another agent's UI local first, then through nudges for the two flows that poll today, approval and exchange turn.** | Phase 3 first wires the zomes' own `post_commit` signals into the bus for the agent's own UI. Then a coordinator change in `administration` and in `exchanges` sends a `Nudge` carrying one `ActionHash` to the agent concerned (the accepted member, the counterparty), as `messaging` already does, and signal routing turns the hash into a fetch and a `StoreEvents` event. The two polls (`useApprovalWatch`, the exchanges poll) drop to a fallback for an offline receiver. No integrity zome changes, so the DNA hash does not change. The messaging store's handler moves onto the bus in the same phase | [05](05-conductor-signals.md), [08](08-implementation-plan.md) Phase 3 |
| **A Foldkit spike and a decision in beta 1.** | Service types, the reference template, rebuilt on Foldkit beside the current stores after U3 and before Phase 2, measured against the same unit tests. The decision is re-opened with the spike's numbers before Phase 2 starts | [00](00-unified-refactoring-design.md) § What deliberately does not change, [08](08-implementation-plan.md) § Phase map |

## Decisions of 30 November 2026

Soushi took these on 30 November 2026, planning beta 1.

| Decision | What it means for the plan | Where it lands |
|---|---|---|
| **The platform upgrade stays in beta 1.** | #303 (SvelteKit 3) and #228 (Effect 4) are not deferred: the upgrade has dragged on too long, and being as current as possible matters for the release of the pilot network. Beta 1 still carries U1 to U3, Phases 0 and 1, PR 3.2 and the Foldkit spike | [08](08-implementation-plan.md) § Phase map |
| **Beta 1 is tagged around 18 January 2027, and stabilisation follows it.** | Beta 2, beta 3 and later betas, possibly release candidates, lead to the full v0.6.0 at the end of Q1 2027, early Q2 at the latest. Phase 2, the rest of Phase 3 and any remote-signal work, which the plan put in "v0.6.0 final", land in those betas; the plan does not assign them to a particular one | [08](08-implementation-plan.md) § Phase map and § Fit with the release train |
| **Tracking issues on the beta 1 milestone.** | One issue each for Phase 0, Phase 1, PR 3.2 and the Foldkit spike, with the plan's PR rows as their checklists | [08](08-implementation-plan.md) § Tracking |

## Verified baseline (2026-11-20 at `f5c799ad`, re-measured 2026-11-30 at `fb7092e8` and 2027-01-02 at `711f26fa`)

Counted at `f5c799ad`, the head of `origin/dev` on 20 November 2026, after #380, again at `fb7092e8`, the head of `origin/dev` on 30 November 2026, after #623, and at `711f26fa`, the head of `origin/dev` on 2 January 2027, after #694.
The commit is named so the numbers stay checkable rather than decaying: re-running the counts on a later `dev` will give different values without any of them being wrong.
Every row states the `git grep` that produces it, run from the repository root; for an older commit, add the commit before the `--`.
The first column keeps the 22 August baseline, taken at `bc0c0ac5`, so the drift is visible.

| Fact | At `bc0c0ac5` | At `f5c799ad` | At `fb7092e8` | At `711f26fa` | Produced by |
|---|---|---|---|---|---|
| `runPromise` / `runSync` / `runFork` call sites in `ui/src` | 148 | 161 | 157 | 147 | `git grep -nE 'run(Promise\|Sync\|Fork)' -- ui/src \| wc -l` |
| of which inside `.svelte` files | 21 | 23, in 14 files | 23, in 14 files | 11, in 7 files | `git grep -nE 'run(Promise\|Sync\|Fork)' -- 'ui/src/**/*.svelte' \| wc -l`, and `-l` for the files |
| `runEffect(` calls inside `.svelte` files | not counted | 225, in 66 files | 222, in 65 files (#542 deleted three with their components) | 222, in 65 files | `git grep -nE 'runEffect\(' -- 'ui/src/**/*.svelte' \| wc -l`, and `-l` for the files |
| `.svelte` files that run an Effect as an uncancellable Promise, either way | not counted | 73 | 72 | 68 | the two `-l` lists above, merged: `(git grep -lE 'run(Promise\|Sync\|Fork)' -- 'ui/src/**/*.svelte'; git grep -lE 'runEffect\(' -- 'ui/src/**/*.svelte') \| sort -u \| wc -l` |
| `ManagedRuntime` files in `ui/src` | 0 | 0 | 0 | 0 | `git grep -l ManagedRuntime -- ui/src \| wc -l` |
| `storeEventBus.on` sites in `ui/src` | 42 | 47 | 48 | 47 | `git grep -n 'storeEventBus\.on' -- ui/src \| wc -l` |
| of which in `hrea.store` | 15 | 18 | 19: the 18 of `createEventSubscriptions`, and `exchanges:loaded` (#556) | 19 | the same, on `ui/src/lib/stores/hrea.store.svelte.ts` |
| of which factory sites in `event-helpers.ts` | 7 | 7 | 7 | 7 | the same, on `ui/src/lib/utils/store-helpers/event-helpers.ts` |
| of which in `components/hrea/test-page/` | 12 | 12 | 12 | 12 | the same, on `ui/src/lib/components/hrea/test-page` |
| of which in production components and routes | 8 | 10, in 7 files | 10, in 7 files | 9, in 6 files | `git grep -n 'storeEventBus\.on' -- ui/src/lib/components ui/src/routes ':!ui/src/lib/components/hrea/test-page' \| wc -l`, and `-l` for the files |
| Typed events in `StoreEvents` | 30 | 34 | 35 (`exchanges:loaded`, #556) | 35 | `sed -n '/^export type StoreEvents/,/^};/p' ui/src/lib/stores/storeEvents.ts \| grep -c "^  '"` |
| Store-to-store imports, forming two cycles | 8 | 13 | 13 | 11, no cycle (#673, #675) | `git grep -nE "from '[^']*\.store\.svelte'" -- ui/src/lib/stores \| wc -l` |
| Store files | 9 | 11 (`exchanges` and `messaging` are new) | 11 | 11 | `git ls-files 'ui/src/lib/stores/*.store.svelte.ts' \| wc -l` |
| Store files that expose `loading` in any form (the interface field, a getter or the rune) | 8 | 11, 10 of them as the literal `loading: boolean` | 11, 10 as the literal | 11, 10 as the literal | `git grep -lE 'loading: boolean|get loading\(|let loading\b' -- ui/src/lib/stores \| wc -l`; the literal alone is `git grep -l 'loading: boolean' -- ui/src/lib/stores \| wc -l` |
| Raw-client zome calls, and those whose payload is neither `null` nor `toZomePayload(...)` (invariant 9) | not counted | not counted | 4, and 0 (#622) | 4, and 0 | `git grep -n 'callZome({' -- ui/src \| wc -l`; the second number is the ratchet's INV9 check, which reads each call's payload |
| Zome coordinators that emit a `Signal` from `post_commit` | 6 | 6 (plus `messaging`, which emits from `recv_remote_signal`) | 6 | 6 | `git grep -l 'fn post_commit' -- 'dnas/requests_and_offers/zomes/coordinator/*/src/lib.rs' \| wc -l` |
| Zome-signal handling in `ui/src` | none | one registry, `onZomeSignal`, used by `messaging` only | unchanged | `messaging`; #705, open, adds a dev-only log of the six domain zomes | `git grep -n 'onZomeSignal' -- ui/src` |
| Unit test files | not counted | 132, with 1,720 tests | 163; the test count was not re-run | 177; the test count was not re-run | `git ls-files ui/tests/unit \| grep -c '\.test\.ts$'`; the test count comes from a full `cd ui && bun run test:unit` |
| `effect` | `^3.14.18` | `^3.14.18` declared, 3.17.11 resolved | unchanged | unchanged | `grep -n '"effect": \["effect@' bun.lock` |
| `@holochain/client` | `0.20.5` | `^0.21.0` | `^0.21.0` | `^0.21.0` | `grep -n '"@holochain/client"' ui/package.json` |
| SvelteKit, Svelte, Vite, TypeScript | not recorded | 2.37.0, 5.38.6, 5.4.19, 5.9.2 resolved | unchanged | 2.70.4, 5.61.1, 8.4.4, 5.9.2 resolved (#672 moved to Vite 8) | `grep -nE '^    "(@sveltejs/kit\|svelte\|vite\|typescript)": \["' bun.lock` |
| SvelteKit adapter | `adapter-static` | `adapter-static` | `adapter-static` | `adapter-static` | `grep -n 'adapter-static' ui/package.json` |
| `package.json` version | not recorded | `0.6.0-alpha.1` | `0.6.0-alpha.2` | `0.6.0-alpha.2` | `grep -n '"version"' ui/package.json` |

At `f5c799ad` the programme had not landed: no `event-log.ts`, `useEffectTask`, `store-coordination.ts`, `entity-state.schemas.ts`, `SignalService` or `ui/scripts/check-invariants.sh` existed.
At `fb7092e8` that is still so (`git ls-files ui | grep -E 'event-log|useEffectTask|store-coordination|entity-state|SignalService|check-invariants'` prints nothing), and the first piece is on `dev`: the ratchet test `ui/tests/unit/seam/invariants.test.ts` (#539), with invariant 9's two entries since #622.
At that commit the event log and `useEffectTask` existed only in the then open pull requests #545 and #546.
At `711f26fa` `event-log.ts`, `useEffectTask.svelte.ts` and `store-coordination.ts` are on `dev`; `entity-state.schemas.ts` and `SignalService` do not exist.
`onZomeSignal` was built for messaging (#308), not as part of the programme.

## Drift since the 22 August baseline

Twenty-one places where the docs and the code disagree, D1 to D21, found by re-running the baseline on `f5c799ad`.
Each names where the docs now say it.

| # | The docs said | The code says now | Corrected in |
|---|---|---|---|
| D1 | 148 `run*` sites, 21 in `.svelte` | 161 sites, 23 in 14 `.svelte` files (163 at `7d746ad4`; #380 removed two) | this file, [00](00-unified-refactoring-design.md), [08](08-implementation-plan.md) PR 0.4 |
| D2 | no doc counts `runEffect` | `runEffect` (`ui/src/lib/utils/effect.ts:8`) is `E.runPromise`; 225 calls in 66 `.svelte` files; 73 files run Effects uncancellably, not 14 | [00](00-unified-refactoring-design.md) invariant 2, [08](08-implementation-plan.md) Phase 0 |
| D3 | 9 stores, 8 with `loading: boolean` | 11 stores, all 11 expose `loading` (10 as the literal `loading: boolean`, `weave` through a `let loading` rune and a `get loading()` getter at `weave.store.svelte.ts:23` and `:277`); `exchanges` and `messaging` are new | [08](08-implementation-plan.md) Phase 2 |
| D4 | 42 `storeEventBus.on` sites | 47: 18 in `hrea.store`, 7, 12, and 10 in 7 production files | this file, [08](08-implementation-plan.md) PR 1.4 |
| D5 | 30 typed events | 34, three of them exchange events | this file |
| D6 | 8 store-to-store imports | 13, still two cycles | [00](00-unified-refactoring-design.md), [08](08-implementation-plan.md) PR 1.8 |
| D7 | PR 1.2 extracts `hreaStore.handle*` methods | They exist, 18 of them, all wired through `createEventSubscriptions` | [08](08-implementation-plan.md) PRs 1.2 and 1.3 |
| D8 | six zomes emit `Signal`, others do not | six emit from `post_commit`; `exchanges` emits nothing; `messaging` emits `Nudge` and `Receipt` from `recv_remote_signal` | [08](08-implementation-plan.md) Phase 3 |
| D9 | Phase 3's gate: agent A approves a service type, agent B's UI reflects it | `post_commit` signals reach only the agent's own client; the gate cannot pass on them. The decision of 20 November covers approval and exchange turn through nudges, not service types, and the gates are rewritten to match | [08](08-implementation-plan.md) Phase 3 gate, [05](05-conductor-signals.md) § Verification |
| D10 | Phase 3 touches the DNA, so it wants its own minor version | its steps are frontend only, except optional 3.6, a coordinator edit, which does not change the DNA hash | [08](08-implementation-plan.md) § Fit with the release train |
| D11 | #134, #138 and #133 are unbuilt designs | all three are closed; #134's bug class was still in the code at `f5c799ad` (`UserDetailsModal.svelte:34`, converted by #549 since) | [08](08-implementation-plan.md) Phase 0 |
| D12 | `@holochain/client` 0.20.5 | `^0.21.0`, #193 closed on 2026-10-22 | this file |
| D13 | `DOCUMENTATION_INDEX.md` links the deleted `app-runtime.md` | fixed; it points at [01](01-application-runtime.md) | nothing to do |
| D14 | "v0.5.2 in alpha testing, v0.6.0 in flight" | `0.6.0-alpha.1`; alpha 2 is due to be tagged on 23 November | [08](08-implementation-plan.md) § Fit with the release train |
| D15 | Phases 0 and 1 are "4.5 weeks" and deliver "six of the eight" | the plan's headings said 2.2 + 2.5 = 4.7 weeks, the rows now sum to 2.1 + 2.6 = 4.7, and its stopping point lists five invariants | this file, [08](08-implementation-plan.md) |
| D16 | polling stays, signals replace nothing | three polls that name a signal as their replacement, and one store that waits for it: `useApprovalWatch` (15 s, #329), the NavBar exchanges poll, the messaging badge poll in the root layout, and the uncached `exchanges` store | [08](08-implementation-plan.md) Phase 3 |
| D17 | 268 passing tests | 132 unit test files and 1,720 tests on 20 November (a full `bun run test:unit` at `f5c799ad`); the project `CLAUDE.md` recorded 646 on 2026-09-14 | [08](08-implementation-plan.md) Phase 4 |
| D18 | README: 07 depends on 02 | [00](00-unified-refactoring-design.md) and [08](08-implementation-plan.md) put 07 first, before 02 | this file |
| D19 | `ui/src` has no signal handling | since #308, `HolochainClientService.onZomeSignal` keeps one listener and per-zome handlers across reconnects; `messaging.store.svelte.ts` registers one, outside the bus, and since #629 a dev build records the six domain zomes' signals in the event log | [08](08-implementation-plan.md) Phase 3 |
| D20 | Foldkit pins `effect: 4.0.0-rc.109`, so adoption is impossible | `effect@latest` is 4.1.4 and `foldkit` 0.171.0 peers `effect: ~4.1.0` | this file § Framing, [00](00-unified-refactoring-design.md) |
| D21 | `effect: ^3.14.18` | declared `^3.14.18`, resolved 3.17.11; Kit 2.37.0, Vite 5.4.19, TypeScript 5.9.2 | this file; the upgrade starts from these |

Docs 01 to 07 and 09 carry the same corrections where they restated a number above: 01 and 09 on the call sites, 02 on the bus, 03 on the imports, 04a on `loading: boolean`, 05 and 09 on signals, 06 on the test count, and 09 on the weeks and the closed issues.
Each edit corrects a figure or a claim and leaves the design alone.

## Evidence sources

Repository facts are counted from the working tree and from `git grep` against `origin/dev`, at the commit each table names.
External facts carry their source inline in each document.
Foldkit's own published TodoMVC benchmark, its `runtime.ts` `resources` doctrine, Effect's layer-memoization docs, and the `holochain-open-dev/common` signals implementation are the four recurring citations.
