# 9. Alignment with the committed pipeline

Why this programme is worth doing now rather than later, mapped to the open issues and pull requests it serves. Every row is a link to work already agreed, not a hypothetical.

## The finding that changed the plan

**All six domain coordinator zomes already emit signals, and no store reacts to any of them.** Since #629 a dev build decodes and records them. `requests`, `offers`, `users_organizations`, `administration`, `service_types` and `mediums_of_exchange` each implement `post_commit` and call `emit_signal` with the same five-variant `Signal` enum. Only `misc`, which owns no entries, does not, and the newer `exchanges` coordinator emits nothing. Since #308, `HolochainClientService.onZomeSignal` is a registry for per-zome handlers, and `messaging` is the only store that registers one; the six domain zomes' handlers record in the event log and do nothing else.

PR #181 states it from the other side: before that PR, "every coordinator zome only did local `post_commit` to `emit_signal`, a cache-invalidation bus for the agent's own UI".

That bus was built and never connected. [Proposal 5](05-conductor-signals.md) is therefore not greenfield work; it is finishing a half-built path whose expensive half is done. Phase 3 drops from three weeks to 1.5, frontend only.

## Mapping

States as of 2 January 2027.

| Committed work | Proposals it depends on | What the architecture buys |
|---|---|---|
| Chat and messaging: #213 and #308 merged, #181 closed without merging, #91 closed on 30 November; PR #188 (derived mailboxes) and PR #172 (stewarding) are still drafts; #51 open | 5, then 2 and 1 | Conversations are membrane-isolated DNA clones, so each open conversation is a subscription with a real lifecycle: acquire on open, release on close, re-acquire on reconnect. `Layer.scoped` models that directly. An ad hoc `client.on` callback does not, and gets it wrong on the reconnect path. Routing messages through the same event vocabulary as local writes means the conversation store reads like every other store |
| Stewarding drop: #197 case model, #198 flag intake, #199 steward queue and case screen, #200 propose-then-concur, #201 findings, all open on beta 1 | 4a, 2, 3 | A tenth domain with a queue, a case screen and a conflict-of-interest read block. The queue is the clearest case for `Stale` and `Refreshing`, which `loading: boolean` cannot express. Stewarding will read users and administration, which is exactly how the third import cycle gets created. "Flag raised, case opened, steward notified" is one readable chain in coordination rather than three subscriptions in three factories |
| `@holochain/client` 0.21.0: #193, closed on 2026-10-22; 0.21.3 comes with the draft #639 | 5 | 0.21.0 kept the decoded signal field as `payload`, but 0.22.0 adds an `AppDirect` signal variant. One Schema decode point makes the upgrade a one-file change. Signals wired ad hoc across the chat work first make it a sweep |
| Holochain 0.7 chain: #192 hdk 0.7 and #194 kangaroo rebase closed; #144 migration open on beta 1; #195 network reset and #143 drift detection moved to v0.7.0; #639 (0.7.3) draft | 4a, 7 | Version drift is a state with several meanings, not a flag. The event log turns a failed migration into an exportable artifact instead of a description |
| Restore and unarchive: #161, open, no milestone | 4a | Another status transition on requests and offers. Each one added to a boolean-plus-error store widens the gap between representable and legal states |
| Pages and scale: #626 (pagination design, draft), #631 to #635, #637, #638 and #640; #636 is on beta 2 | 4a, 2 | Paged lists rewrite the stores Phase 2 converts, so how an entity state carries a page has to be settled before PR 2.1 (#650) |
| Messaging into the seven layers: #494 | 3 | Takes the four `messaging` store imports ([03](03-store-import-boundary.md)) |
| Module contract for conversations and hREA: #249 | 2, 3 | Optional modules need reactions in one place and no import towards the module |
| Signals and notifications: #12, #649, #51 (draft PR #227) | 5 | One substrate for live updates, replaced polls and notices |
| Platform: #303 (SvelteKit 3; U1 merged as #672), #228 (Effect 4) | 1, 4a | Both are open; code written on Effect 3 before U3 has to be migrated by it |

## Three alpha-test bugs that were these designs, unbuilt

All three are now closed: #134 on 2026-09-07 and #138 on 2026-09-07 (fixed through network reachability in `utils/network-status.ts`), #133 on 2026-09-08. #549 converted the detail modals, `UserDetailsModal.svelte` among them; components still hold 11 direct runs and 222 `runEffect` calls at `711f26fa`.

**#134, update then navigate produces a Wasm deserialize error.** The tester wrote: "I got impatient, I clicked update on the Request then clicked View Requests like I was exiting the edit screen." That is an in-flight effect with no owner. `E.runPromise` returns a Promise and no fiber, so nothing can interrupt it when the view goes away. [Proposal 1's Phase 0](01-application-runtime.md) exists to close exactly this class, and it is the cheapest item in the programme.

**#138, connection status reads Connected in airplane mode.** `ui/src/lib/services/connection.service.ts:83` computes `isConnected = hc.isConnected && hc.client !== null`. Neither operand changes when the network disappears, so the indicator reports an unrefuted assumption as a fact. This is [proposal 4a](04a-entity-lifecycle-states.md)'s argument in one line: a boolean cannot say "believed connected, last confirmed 40 seconds ago". The honest type is a union with a verification timestamp.

**#133, request form links and organization fields do not persist on save.** P1-critical. Silent partial failure is the class that survives when nothing forces a component to handle every state, and when a store can be `loading: false` with stale data and a null error at the same time.

## The counterweight, stated plainly

Phases 0 and 1 are 4.7 weeks by the plan's estimate, and part of both has landed ([08](08-implementation-plan.md) § Status on 2 January 2027).
`dev` runs on Holochain 0.7, and what is left of that chain is in the table above.
The stewarding drop (#197 to #201), pages and scale and the platform upgrade share beta 1 with what remains.

The argument for doing it anyway is not that the refactor is more valuable than the features. It is that two new domains are about to be built, and each one built the current way is a debt paid twice: once now at feature speed, once later at retrofit speed. The import cycles are gone since #673 and #675, and the rule that would keep them out is not in place yet. The 19 cross-domain subscriptions inside `hrea.store` can acquire a sibling set inside a conversation store. The 11 direct and 222 `runEffect` calls in components can keep growing only if the ratchet's ceilings are raised, which its header forbids.

The middle path this section first offered, take Phase 0 only and then reassess, has been passed: most of Phase 0 is on `dev` and Phase 1 started on 24 December.
