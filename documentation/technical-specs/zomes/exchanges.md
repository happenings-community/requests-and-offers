# Exchanges Zome (`exchanges_integrity`, `exchanges_coordinator`)

## 1. Overview

- **Purpose**: Records what two members agreed and what happened, as six append-only entry types. An exchange starts when a member registers interest in a listing, becomes an agreement when either party writes the terms up, and accumulates a response, two completions, two reviews or a cancellation as it runs.
- **Status**: Shipped in v0.6.0-alpha.1 (#239) as the interim record. The hREA mirror (#250, #255) maps it onto Valueflows commitments and events; the mirror replaces the storage, not the meaning.
- **Status is derived, never stored**: no entry carries a state field. `derive_status` reads the entries present and returns one of seven states, so two agents reading the same DHT data reach the same answer with no write to disagree about.
- **Append-only**: updates are refused outright, and only an `Interest` may be deleted, by its own author. The rules live in validation rather than in the coordinator, so a hand-rolled client cannot bypass them.
- **Zome structure**:
  - `exchanges_integrity`: entry and link definitions, and every validation rule.
  - `exchanges_coordinator`: the callable surface, the party derivation, and the read model.

The reasoning behind the six-entry shape: [`documentation/architecture/EXCHANGE_RECORD.md`](../../architecture/EXCHANGE_RECORD.md).

## 2. Integrity Zome (`exchanges_integrity`)

### 2.1. Entry Types

```rust
pub struct Interest {
  pub listing: ActionHash,      // Create of an Offer or a Request
  pub listing_type: ListingType,
  pub user: ActionHash,         // the interested member's user Create
}

pub struct Agreement {
  pub listing: ActionHash,
  pub listing_type: ListingType,
  pub interest: ActionHash,
  pub counterparty: ActionHash, // the party who owes the answer
  pub provider: ActionHash,
  pub receiver: ActionHash,
  pub primary: ExchangeTerm,    // the service provided
  pub reciprocal: ExchangeTerm, // what the provider receives
  pub medium: String,             // the medium's name, as the revision below reads
  pub medium_hash: ActionHash,    // the medium, by its original
  pub reciprocal_offer: Option<ActionHash>, // a service return's offer, by its original
  pub medium_revision: Option<ActionHash>,           // the revision `medium` is read from; None for the original
  pub reciprocal_offer_revision: Option<ActionHash>, // the revision the return's title is read from
  pub listing_revision: Option<ActionHash>,          // the revision of the listing the agreement was made against
  pub terms: String,
  pub delivery_timeframe: Timeframe, // a preset counted from acceptance, or a window of dates (#380)
  pub counters: Option<Countering>, // set on a counter-proposal (#333)
}

pub struct Countering { pub agreement: ActionHash, pub decline: ActionHash } // the proposal answered, and its decline

pub struct Response { pub agreement: ActionHash, pub accepted: bool, pub note: String }
pub struct Completion { pub agreement: ActionHash }
pub struct Review { pub agreement: ActionHash, pub rating: u8, pub on_time: bool, pub as_agreed: bool, pub comment: String }
pub struct Cancellation { pub agreement: ActionHash, pub note: String }
```

`ExchangeTerm` carries a `direction` (`Provide` / `Receive`), a `resource_conforms_to` string, a `resource_kind` (`Service` / `Currency` / `Gift` / `Tbd`) and an optional `Quantity { value: String, unit: String }`.
The `value` is an exact decimal string such as `"12.50"`, never a binary float (see [Quantities](#quantities) below).

### 2.2. Validation Rules

Validation may read only what the entry names, through `must_get_valid_record`; it reads no links and no live state. Every referenced hash must resolve to a **Create**, so no entry can hang off an update or a delete.

| Entry | Who may write it | What must hold |
|---|---|---|
| `Interest` | the member the `user` hash resolves to | the listing is a Create; the interest names its own author's user; the author holds no other interest on that listing that they have not withdrawn (read on their own chain) |
| `Agreement` | either party | provider, receiver and counterparty agree with the listing type and its parties; primary is `Provide` + `Service`; reciprocal is `Receive`; both terms pass the kind rule; `medium` is the name of the medium revision it names (`medium_revision`, or the original), which is a revision of `medium_hash`; a service return's title is read from `reciprocal_offer_revision` (or the original offer), a revision of `reciprocal_offer`; `listing_revision`, when set, is a revision of `listing`; `delivery_timeframe` passes the timeframe rule (a window ends after the action that writes it, within 365 days, and does not start after it ends); when `counters` is set, the author is the countered proposal's counterparty, or someone standing for an organisation's listing on that side (`listing_grant`), the previous action is their declining Response to it, and only quantities and the timeframe differ, each quantity present on both sides keeping its unit, and the timeframes compared as values |
| `Response` | the agreement's `counterparty`, or a stand-in for it (below) | the agreement is a Create; the author has not already answered it (read on their own chain) |
| `Completion` | either party, or a stand-in for the listing's side | the agreement is a Create |
| `Review` | either party, or a stand-in for the listing's side | `rating` is 0 to 5 (a `u8`, so negatives cannot be expressed) |
| `Cancellation` | either party, or a stand-in for the listing's side | the agreement is a Create |

**The member grant** (#378). An `Interest` and an `Agreement` each carry, in their `grant` field, a member grant held by their author: starting an exchange and proposing terms are acts of an accepted member. The coordinator sets the field. The four later steps carry no member grant; each names an agreement, and only a party to it, or someone standing for an organisation's listing with ManageListings (its `listing_grant`, below), may write them. Forged writes: `an_interest_carries_the_member_grant_its_author_holds` in `grants.rs`, `an_agreement_carries_the_member_grant_its_author_holds` in `exchanges_attacks.rs`.

**Standing for an organisation's listing** (stewarding step 3). On a listing posted for an organisation, the listing's side of an exchange is the organisation's, so its people carry on when the poster leaves. That side may be the poster or anyone holding ManageListings for the organisation: named as the listing-side party on a first proposal, or writing a response, counter, completion, review or cancellation in the named party's place. Each such entry carries `listing_grant`, the stand-in's ManageListings grant, and validation checks it against the organisation the listing's original record names (`ListingSideCannotStand` otherwise). On any other listing, and for the poster themselves, `listing_grant` is `None`. The people named in the agreement stay its parties; readers sort completions and reviews by side, not by author. Validation cannot see who else is answering, so two stand-ins answering within seconds of each other is possible: the app writes a response only while the agreement has none, and readers take the first answer. A stand-in's response reads their whole chain for an earlier answer, a cost paid only in that case. Forged writes: `a_proposals_listing_side_is_its_poster_or_stands_for_it` in `exchanges_attacks.rs`. A stand-in never answers a proposal about their own interest: a member who holds ManageListings and proposes to the organisation's listing is answered by someone else (`ResponseToOwnProposal`, and the app refuses first, for a response and a counter alike). Validation compares device keys: the interest's author with the response's. A member whose second device holds ManageListings could, with a modified client, answer from that device; the app compares people and refuses. Closing that needs validation to resolve a device to its person, as it does nowhere else in exchanges yet.

**The kind rule** (`validate_term`): a `Gift` or `Tbd` term names no resource and carries no quantity; a `Service` or `Currency` term names the specification it conforms to. Any quantity present must be a well-formed decimal (see [Quantities](#quantities)), greater than zero, and carry a unit.

### Quantities

A quantity's `value` is a decimal string, so an amount is exact: `"0.1"` is one tenth, not the nearest binary float.
`Quantity` covers hours as well as currency, which is why the value is a decimal string and not an integer count of minor units.

`decimal_problem` in the integrity zome is the one rule for the spelling:

- ASCII digits and at most one dot, nothing else: no sign, no exponent, no spaces, no thousands separator, no `NaN` or `inf`.
- At least one digit before the dot and, when there is a dot, at least one after it: `".5"` and `"5."` are refused, `"0.5"` is accepted.
- At most 9 digits before the dot and 6 after it, so at most 15 significant digits, which an f64 holds exactly enough for the one conversion at the hREA boundary.
- No leading zero except a lone `"0"` before the dot: `"01"` and `"00.5"` are refused.
- The value must be greater than zero. `"0"` and `"0.000"` are well formed but are not a quantity; a term with no quantity carries `None`.

Trailing zeros are kept as written, so `"1.5"` and `"1.50"` are two spellings of one amount.
A counter compares quantities with `same_amount`, which reads both as numbers, so re-spelling an amount does not count as changing it.
Never compare the strings with `==` for this.

The UI mirrors the rule in `ui/src/lib/utils/decimal.ts`, which also does the exact comparison and sums, and in the `ExchangeQuantity` schema.
What a member types is read by `parseTypedDecimal`: a decimal comma becomes a dot (`"2,5"` is 2.5), except a comma followed by exactly three digits (other than after a lone `0`) or beside a dot, which is refused, so `"1,000"` is never read as one; `typedDecimalProblem` tells the member to write it as `1000`.
Both sides are tested with the same malformed inputs.
The rule and the comparison live in `utils::decimal`, shared by the exchanges zome and the listing zomes; the exchanges zome re-exports them.

**Three kinds of hours** (#380), kept apart in code, docs and copy:

1. A listing's **estimate** (`time_estimate_hours`): how long the task takes, an exact decimal string, zero allowed. It describes the task and is never exchanged.
2. The **service's hours** on an agreement: the primary term's quantity, unit `hours`. A proposal starts from the listing's estimate, as written (so 1.1 stays `"1.1"`); an estimate of zero gives no quantity, since a quantity is above zero. A counter can change them.
3. **Hours as payment**: a time-bank medium, which an administrator can add (it is not one of the default mediums). They are the reciprocal term, carried from the listing's `amount` when its unit is the name of the medium chosen. Never from the estimate. Only a currency-type medium settles with a quantity: a base-type medium (the medium form's example "Time Banking" is one) gives a gift return term, as it did before #380, so an administrator adds a time bank as a currency-type medium for its hours to be carried.

This is a change to the `Agreement` entry format (`value` was an `f64`), so it changes the DNA hash and old entries cannot be read.
It is acceptable inside the alpha 2 network reset.

**Refused outright**: every update of all six types (on the entry op, the record op, and the op the original's authorities receive), every link delete, and every entry delete except an `Interest` deleted by its author.

### 2.3. Link Types

| Link | Base | Target | Purpose |
|---|---|---|---|
| `ListingInterests` | listing Create | `Interest` | who is interested in this listing |
| `UserInterests` | user Create | `Interest` | the member's own interests |
| `ListingAgreements` | listing Create | `Agreement` | agreements written against this listing |
| `UserAgreements` | user Create | `Agreement` | written for both parties, so either can list their exchanges |
| `AgreementResponses` | agreement Create | `Response` | the single answer |
| `AgreementCompletions` | agreement Create | `Completion` | one per party |
| `AgreementReviews` | agreement Create | `Review` | one per party |
| `AgreementCancellations` | agreement Create | `Cancellation` | the cancellation, if any |
| `AgreementCounters` | agreement Create | counter `Agreement` | the next round; written by the counter's author |

## 3. Coordinator Zome (`exchanges_coordinator`)

### 3.1. Derived state

`derive_status` reads the entries and returns, in this order:

| Condition | Status |
|---|---|
| a cancellation exists | `Cancelled` |
| no response yet | `Proposed` |
| response is not accepted | `Declined` |
| both parties completed, both reviewed | `Reviewed` |
| both parties completed | `Complete` |
| either party completed | `OneSideDone` |
| otherwise | `Agreed` |

**Once per side is the coordinator's rule.** Validation reads one entry at a time and cannot see a side's other entries, so it does not refuse a second completion or review on the same side, nor, from a stand-in, a second response or cancellation; the coordinator refuses each before writing. A modified client can still write one, so every reader takes the earliest record of each kind on each side, by timestamp and then action hash, and all agree whatever order links come back in.

A cancellation written before any response reads as *withdrawn* rather than *cancelled* in the UI; the record does not distinguish them, the read does (`statusLabel` in `ui/src/lib/utils/exchange-ui.ts`).

### 3.2. Functions

| Function | Input | Returns | Notes |
|---|---|---|---|
| `create_interest` | `CreateInterestInput` | `Record` | refuses a member's interest in their own listing, in a removed listing, and a second while their first stands; refuses a suspended or closed organisation's listing (`ListingsPaused`) |
| `withdraw_interest` | `ActionHash` | `ActionHash` | deletes the interest; the only delete the zome allows |
| `get_interests_for_listing` | `ActionHash` | `Vec<Record>` | |
| `get_my_interests` | `()` | `Vec<Record>` | |
| `create_agreement` | `CreateAgreementInput` | `Record` | parties derived here and re-derived in validation; refuses a removed listing (the coordinator's rule: validation cannot see which revision is latest); refuses a suspended or closed organisation's listing (`ListingsPaused`), and a return offer that is not shown publicly; records the listing's latest revision, and the medium's and the return offer's revisions their label and title come from, refusing a label or title that is not the latest (`MediumRenamed`, `ReturnOfferChanged`); refuses a listing whose service type, or a medium, is no longer approved (`ServiceTypeRetired`, `MediumRetired`) |
| `respond_to_agreement` | `RespondInput` | `Record` | the counterparty accepts or declines; once, and never after a cancellation, so a withdrawn proposal cannot be accepted; a stand-in never answers a proposal about their own interest; a proposal on a removed listing can be declined, not accepted; an acceptance is refused on a suspended or closed organisation's listing, when the return offer has since been removed or paused, and when the listing or the return offer has a newer revision than the agreement names (`ListingRevised`, `ReturnOfferRevised`): changed terms need both parties to agree again, so a new proposal. Declining is never refused. Validation cannot see which revision is latest, so a modified client can still accept; the parties see the revision the agreement names |
| `counter_agreement` | `CounterAgreementInput` | `Record` | declines the proposal and writes the counter in one call; counterparty (or a stand-in, never for a proposal about their own interest) only, while unanswered and not cancelled; refuses a removed listing, since a counter is a new proposal; refuses a suspended or closed organisation's listing, a return offer since removed or paused, and a proposal whose listing or return offer has changed since (`ListingRevised`, `ReturnOfferRevised`), as a counter keeps its terms, or whose service type or medium has been retired |
| `complete_agreement` | `ActionHash` | `Record` | one completion per side (a party, or someone standing for the listing's side) |
| `review_agreement` | `ReviewInput` | `Record` | |
| `cancel_agreement` | `CancelInput` | `Record` | |
| `get_exchange` | `ActionHash` | `Exchange` | the read model: agreement, children, derived status, `countered_by` when a counter answers it, and `revised` on an open proposal whose listing or return offer has changed since it was made (the exchange page then offers Decline or Withdraw, with a "Revised" chip, and neither Accept nor Counter) |
| `get_my_exchanges` | `()` | `Vec<Exchange>` | both roles, through `UserAgreements` |
| `get_exchanges_for_listing` | `ActionHash` | `Vec<Exchange>` | |

**The caller never names the parties.** `create_agreement` takes the listing, the interest and the terms; it reads the listing's author (or, when the caller stands for an organisation's listing, the caller) and the interest's author, decides provider, receiver and counterparty from the listing type, and writes them into the entry. Validation derives them again from the same records and refuses a mismatch, so a client that lies about who provides is refused rather than trusted.

### 3.3. Cross-zome interactions

`exchanges_coordinator` declares only `utils`, `hdk`, `serde` and `exchanges_integrity`, and calls exactly two other coordinators:

- `users_organizations`: `get_agent_user`, to resolve the acting agent to an accepted user.
- `administration`: `check_if_entity_is_accepted`, so a suspended member cannot write.

It has no dependency on messaging, and it should keep none: conversations arrive in alpha.2 beside the exchange process as a module, not under it.

## 4. Frontend layers

The domain follows the seven-layer architecture described in `CLAUDE.md`:

| Layer | Where |
|---|---|
| Service | `ui/src/lib/services/zomes/exchanges.service.ts` |
| Store | `ui/src/lib/stores/exchanges.store.svelte.ts` |
| Schema | `ui/src/lib/schemas/exchanges.schemas.ts` |
| Errors | `ui/src/lib/errors/exchanges.errors.ts` |
| Composables | `ui/src/lib/composables/domain/exchanges/` |
| Components | `ui/src/lib/components/exchanges/`, `ui/src/routes/(public)/exchanges/` |
| Testing | `tests/sweettest/tests/exchanges.rs`, `ui/tests/unit/**`, `ui/tests/e2e/specs/09-exchanges.spec.ts` |

Two decisions worth knowing before changing this code:

- **The schema layer mirrors the integrity zome, rule for rule, and is enforced at the store boundary** rather than in each form. A write the DHT would refuse is refused in the browser with a message a member can act on, and a new surface cannot forget to validate. Nothing in the schema file is stricter than the zome; a rule the zome does not enforce belongs in the composable that owns the form.
- **The store holds no cache.** Every read model is mutable by the counterparty from another agent, and the whole surface turns on whose move it is, so a cached read would tell a member the exchange is waiting on someone it is not. Revisit when signals replace the poll (#51, #213).

## 5. Testing status

- **Sweettest** (`tests/sweettest/tests/exchanges.rs`): the two-agent walk through the whole lifecycle, asserting the derived status from the other conductor at each step. Run with `--test-threads=1`: four tests in parallel is eight conductors on one machine and the consistency waits time out.
- **Unit**: the schema rules, the store's refusal to call the zome with an input the DHT would refuse, and the pure predicates behind the list and the detail page.
- **E2E** (`09-exchanges.spec.ts`): the interest and proposal path. The accept and complete transitions are the named gap.

## 6. Known gaps

| Gap | Where it is tracked |
|---|---|
| The zome's own `derive_status` unit tests | #258 |
| One service type per listing, enforced in the entry | #256, #257 |
| The hREA mirror of this record | #250, #255 |
| `get_agent_user` is the fifth copy of one shape across coordinators | #222 |
| The propose form's composable, and `UIExchange` moving into the schema file | after #256 lands |
