# hREA Integration Specification

## Overview

This document details the integration of hREA (Holochain Resource-Event-Agent) within the Requests & Offers application. hREA provides the foundation for managing economic flows, resource tracking, and agent relationships in our Holochain-based system.

## Economic Flow Model

The application implements the following hREA economic flow with integrated feedback mechanisms:

```text
Agent -> Proposal (Requests/Offers) -> Intent -> Agreement -> Commitment -> Economic Event -> Resource
                                                      ↓
                                              Feedback Process ← Agent
```

> **Note:** `Resource` in the flow above refers to `EconomicResource` — a concrete instance produced or transferred as the result of an Economic Event. This is distinct from `ResourceSpecification`, which describes the *type* of resource. Service Types and Mediums of Exchange are `ResourceSpecification`s referenced by Intents — they are never EconomicResources.

Each step serves a specific purpose in the collaborative ecosystem:

- `Agent`: Participants in the ecosystem (individuals or organizations)
- `Proposal`: Encompasses both Requests (Intents for receiving) and Offers (Intents for providing)
- `Intent`: The underlying purpose or goal of the proposal (service or medium of exchange)
- `Agreement`: Mutual acceptance and alignment between parties
- `Commitment`: Confirmed obligation to fulfill the agreed terms
- `Economic Event`: Actual record of fulfillment or action taken (conditional on positive feedback)
- `Resource`: The tangible or intangible outcome affected by the event
- `Feedback Process`: Critical validation mechanism that conditionally enables fulfillment

For MVP simplicity, we merge Requests/Offers with Proposals and Intents in the user experience while maintaining the underlying hREA structural complexity.

## Feedback-Driven Economic Flow

### Feedback Process Rules

Based on the exchange process clarifications and hREA mapping diagram, the feedback mechanism operates as follows:

1. **Feedback Initiation Rights**:
   - The agent that initiates a request has the right to provide feedback
   - The agent that accepts an offer has the right to provide feedback
   - The agent performing work (on request) or providing service (from offer) can **request** feedback

2. **Feedback-Conditional Fulfillment**:
   - Economic events fulfill commitments **conditionally** based on positive feedback
   - Fulfillment implementation can be delayed to optimize the feedback process
   - This creates a quality assurance layer in the economic flow

3. **Feedback Process States**:
   - `Pending Feedback`: Work completed, awaiting feedback
   - `Feedback Requested`: Worker/provider has requested feedback from recipient
   - `Positive Feedback`: Enables commitment fulfillment and economic event creation
   - `Negative Feedback`: Triggers resolution process before fulfillment

### hREA Mapping Implementation

Based on the provided hREA mapping diagram, the flow operates as:

```
Alice (Agent) --make--> Proposal (Request/Offer) --represent--> Resource Specifications
                                    ↓ bundle
Bob (Agent) --make--> Agreement --bundle--> Commitments --fulfills--> Economic Event
                         ↑                                                ↓
                    Feedback ←--ask for--← Bob                    Commitment Completion
                         ↓
              if feedback is positive → fulfills commitments
```

This ensures that:

- **Alice** creates requests that represent resource specifications (Service Types)
- **Bob** can make offers and later request feedback from Alice
- **Agreements** bundle commitments from both parties
- **Economic Events** are created only when feedback is positive
- **Feedback validation** acts as a quality gate for commitment fulfillment

## Economic Flow Visualization

```mermaid
graph TD
    %% Agents and Initial Actions
    A[Agent Alice] -- make --> R[Request Proposal]
    B[Agent Bob] -- make --> O[Offer Proposal]

    %% Resource Specifications
    R -- represent --> RS[Resource Specification<br/>Service Types]
    O -- represent --> RS

    %% Agreement Formation
    R -- bundle --> AG[Agreement]
    O -- bundle --> AG
    AG -- bundle --> C1[Commitment from Bob]
    AG -- bundle --> C2[Commitment to Alice]

    %% Work Completion and Feedback Request
    C1 -- Work Performed --> WC[Work Completion]
    B -- ask for --> FP[Feedback Process]

    %% Feedback Validation
    A -- provides --> FB[Feedback]
    FB -- if positive --> EE[Economic Event]
    FB -- if negative --> RP[Resolution Process]

    %% Fulfillment
    EE -- fulfills --> C1
    EE -- fulfills --> C2
    EE -- affects --> RES[Resource]

    %% Alternative Resolution
    RP -- may lead to --> EE

    class A,B agent
    class R,O proposal
    class AG,C1,C2 agreement
    class FP,FB feedback
    class EE event
```

## Core Components Integration

### 1. Agent Ecosystem

#### Agent Types

- **Individual Agents**: Users with specific skills and capabilities
- **Organizational Agents**: Collectives with collective resources and needs
- **Project Agents**: Specialized organizations with specific goals

#### Agent Feedback Responsibilities

- **Request Initiators**: Provide feedback on received services
- **Offer Acceptors**: Provide feedback on delivered outcomes
- **Service Providers**: Can request feedback to enable fulfillment
- **Quality Assurance**: Participate in resolution processes for negative feedback

### 2. Enhanced Proposal System

#### Dual Nature of Proposals

Proposals in our system serve a dual purpose:

- **Requests**: Map to hREA proposals bundling intents expressing the need to receive resources or services
- **Offers**: Map to hREA proposals bundling intents expressing the willingness to provide resources or services

#### Resource Specification Integration

Both Requests and Offers reference hREA ResourceSpecifications:

- **Service Types**: Standardized categories of services and skills (our Service Types system)
- **Medium of Exchange**: Methods of value transfer (time, money, barter, etc.)
- **Quality Metrics**: Standards for evaluating service delivery

> **Important:** Service Types and Mediums of Exchange are hREA **ResourceSpecifications** only — they define categories and types, not concrete resource instances. `EconomicResource` entries are not created for Service Types or Mediums of Exchange; those arise only from Economic Events in a completed exchange.

### 3. Agreement and Commitment Workflow

#### Agreement Formation

- Mutual acceptance between requesting and offering agents
- Bundling of complementary commitments
- Definition of feedback criteria and success metrics
- Establishment of quality assurance framework

#### Commitment Management with Feedback Integration

- **Commitment Creation**: Formalized obligations with feedback requirements
- **Progress Tracking**: Monitor commitment fulfillment stages
- **Feedback Triggers**: Automatic prompts for feedback at completion milestones
- **Conditional Fulfillment**: Economic events created only after positive feedback

### 4. Feedback-Enhanced Economic Events

#### Economic Event Creation Process

1. **Work Completion**: Service provider completes committed work
2. **Feedback Request**: Provider can request feedback from recipient
3. **Feedback Evaluation**: Recipient provides positive/negative feedback
4. **Conditional Event**: Economic event created only with positive feedback
5. **Resource Impact**: Resources affected based on successful completion

#### Quality Assurance Integration

- **Feedback Validation**: Ensure feedback quality and authenticity
- **Dispute Resolution**: Handle negative feedback through mediation processes
- **Reputation Tracking**: Build agent reputation based on feedback history
- **Continuous Improvement**: Use feedback data for system optimization

### 5. Resource and Value Flow Management

#### Resource Specifications as Service Types

- Map traditional "skills" to hREA ResourceSpecifications
- Enable standardized service categorization
- Support skill matching and discovery
- Facilitate quality benchmarking

#### Value Exchange Mechanisms

- **Direct Service Exchange**: Skills for skills
- **Mediated Exchange**: Services for tokens/credits
- **Hybrid Models**: Combination of direct and mediated exchange
- **Reputation-Based**: Quality feedback influences exchange rates

## Technical Implementation Strategies

### Feedback System Architecture

#### Feedback Data Structures

```typescript
interface FeedbackProcess {
  id: string;
  commitmentId: string;
  requesterId: AgentId; // Who can request feedback
  providerId: AgentId; // Who provides feedback
  status: "pending" | "requested" | "completed";
  feedback?: FeedbackEntry;
}

interface FeedbackEntry {
  rating: "positive" | "negative";
  comments: string;
  timestamp: Date;
  providedBy: AgentId;
}
```

#### Conditional Economic Events

- Economic events include feedback validation
- Delayed fulfillment patterns for quality assurance
- Automated triggers based on feedback outcomes
- Integration with existing hREA event structures

### Matching and Discovery

#### Enhanced Matching Algorithms

- **Quality-Weighted Matching**: Consider agent feedback history
- **Service Type Alignment**: Match based on ResourceSpecification compatibility
- **Feedback-Informed Recommendations**: Prioritize high-rated providers
- **Risk Assessment**: Factor feedback patterns into matching decisions

#### Search and Filtering

- **Feedback-Enhanced Search**: Include quality metrics in search results
- **Reputation Filtering**: Filter by agent feedback scores
- **Service Quality Indicators**: Display historical performance data
- **Trust Network Navigation**: Leverage feedback networks for discovery

### Performance and Scalability

#### Feedback Data Optimization

- **Efficient Feedback Storage**: Optimized data structures for feedback queries
- **Aggregated Reputation Scores**: Pre-computed quality metrics
- **Feedback Indexing**: Fast retrieval of feedback history
- **Privacy-Preserving Analytics**: Aggregate insights while protecting individual privacy

### Privacy Architecture

Exchange records are public on alpha 2.
Every entry of the `exchanges` zome (interest, agreement, response, completion, review, cancellation) is a public entry: its author publishes it to the DHT, and any agent on the network, administrators included, can read it.
hREA's entries, the mirror's Commitments and EconomicEvents among them, are public as well: the pinned `happ-0.5.0-beta.1` declares no private entry type.
No capability grant restricts the exchange zome's functions to the two parties; the coordinators' only unrestricted grants are the `recv_remote_signal` of the messaging zome and of the administration zome (which receives an invitation's hash, or news of a status change, as a cue to read again, never as content).
There is no `conversations` zome: a conversation is the `messaging` zome, which encrypts a message's content to each recipient's key while who wrote to whom, and when, stays public.

Public records let both parties and their peers validate each step against the one before it.
Private exchange data would be a design of its own: a private entry is validated only on its author's chain, so the rules that today refuse a forged counter or a second live interest would need another anchor.
The earlier design for private exchanges is kept in [Exchange Process, Privacy Model](../requirements/post-mvp/exchange-process.md#privacy-model-critical).

## Future Evolution

### Planned Enhancements

1. **Machine Learning Integration**: AI-powered feedback analysis and quality prediction
2. **Advanced Reputation Systems**: Multi-dimensional trust scoring
3. **Automated Quality Assurance**: Smart contracts for feedback validation
4. **Cross-Platform Feedback**: Integration with external reputation systems

### Integration Roadmap

1. **Enhanced Feedback Analytics**: Detailed insights into service quality trends
2. **Predictive Quality Scoring**: AI-driven quality predictions
3. **Automated Dispute Resolution**: Smart mediation for negative feedback
4. **Ecosystem Health Monitoring**: System-wide quality and satisfaction metrics

### MVP Implementation Priorities

For the initial release, focus on:

1. **Basic Feedback Workflows**: Simple positive/negative feedback with comments
2. **Conditional Fulfillment**: Economic events triggered by positive feedback
3. **Quality Indicators**: Basic reputation scoring and display
4. **Feedback Request System**: Allow service providers to request feedback
5. **Dispute Handling**: Manual process for negative feedback resolution

This feedback-driven approach ensures quality while maintaining the decentralized nature of the hREA economic model, creating a self-regulating ecosystem where quality service delivery is incentivized and validated through peer feedback.

![hREA Mapping Diagram](../assets/images/requests-and-offers-hrea-mapping.png)


## Implementation status (September 2026, feat/exchanges-hrea-mirror)

The mirror is live end to end, event-driven and UI-layer only: the R&O
zomes do not know hREA exists. Store events (`request:created`,
`offer:created`, `exchange:accepted`, `exchange:completed`,
`exchange:cancelled`, `exchanges:loaded`) drive
handlers in `hrea.store.svelte.ts`; removing those handlers removes the
integration.

What is implemented:

- Listings mirror as Proposals with two reciprocal Intents (work +
  transfer), linked via `proposeIntent`.
- Accepted exchanges mirror as an Agreement plus primary and reciprocal
  Commitments, with structured quantities backed by seeded hREA Units
  (hours, days, each). An exchange quantity is an exact decimal string in
  R&O; `measureOf()` in `agreement-commitment.mapper.ts` converts it to a
  number at that one place, because hREA stores `has_numerical_value` as an
  f64 until
  [h-REA/hREA#382](https://github.com/h-REA/hREA/issues/382) lands.
- Each party's completion records an EconomicEvent (`realizationOf` the
  agreement) and marks their Commitment `finished`. Both sides verified
  on two peers.
- Every accepted exchange has both Commitments, as the design system's hREA page draws it (alpha 2).
  A reciprocal that moves no resource (a gift, or a term to be discussed) is a Commitment with no `resourceConformsTo` and the note "Nothing owed, framed by <medium>", and the receiver's side done is an EconomicEvent with no resource that fulfils it.
  A listing whose medium is a base category (Time Banking) publishes its reciprocal Intent with no resource either; the medium keeps its ResourceSpecification.
- An edit, an archive or a removal retires every Proposal hREA holds for the listing, with its Intents (`retireListingProposals`); an edit then mirrors it afresh, but only when retiring succeeded or there was nothing to retire (`replaceListingProposal`). hREA keeps every record, so a second Proposal could not be taken back: when hREA cannot be read, or a Proposal will not delete, an edit writes nothing and the listing keeps its old Proposal until a later edit. A delete or an archive still retires the Proposal mapped in this session when hREA cannot be read.
  Proposals are found by the `Original <kind> hash` line of their note, read from the note's mapping block only (after its last `--- hREA Mapping ---` line, since the note opens with the listing's description, which its author writes), and matched by chain root, so one written before a reload, or under a revision's hash (My Listings names a listing by its latest revision), is found too.
  Each Proposal is deleted before its Intents, and an Intent that will not delete is logged and left, so one failure part-way does not leave a listing that can never be retired. A retired Proposal leaves the in-memory map under every hash it was mapped by, and one known only from the map that will not delete, when hREA's list was read and does not show it, is taken as already gone (a Proposal written moments ago that the list has not caught up with, whose delete then fails, is missed that way; its note still names the listing, so the next edit or delete retires both). One retirement or replacement runs at a time per kind of listing, so two quick edits, or an edit and a delete, cannot both read hREA before either writes; it is per kind rather than per hash because the same listing reaches the store under more than one hash. Creating a listing's first Proposal does not take it, so a create still in flight can race a quick edit.
  Listings are removed by status, never deleted. A removal reads the listing's chain first (`listingChain`) and sends it on the `request:deleted` and `offer:deleted` events, which keep their old names; a Proposal whose noted hash is in it is retired. A restore sends `request:created` or `offer:created`, so the listing is mirrored afresh, as a new one is.
- `ref:` notes carry the hash in base64 (`ref:serviceType:uhCkk…`); every reader still matches the byte list older notes carry (`utils/hrea-ref.ts`).
- A mirror that fails when an exchange is accepted (the conductor away, a
  refusal) is repaired, not lost. Each read of a member's own exchanges
  (a page load, the nav bar's polling, Messages) emits `exchanges:loaded`,
  and the hREA store mirrors each accepted exchange that the mapper maps,
  whose acceptance that member wrote (they are its `counterparty`), that
  neither side has marked done, and of which hREA holds no Agreement with
  its primary Commitment (`exchangesToMirror`). The repair stays with the
  member who would have written the mirror, so an administrator never
  writes a party's Commitments and two parties never race to write one
  Agreement. An exchange cancelled since it was accepted is mirrored and
  then its Commitments finished, as the cancellation would have done. One
  read of hREA's lists sorts out what it holds, remembered for the
  session, from what it does not, which is read again inside the
  one-at-a-time lock before it is written. An exchange whose mirror is
  still writing is left to that mirror. Each
  exchange is tried once a session, so the polling does not ask hREA again
  on every reload. A pass whose own read of hREA failed has tried nothing:
  its exchanges are asked again on the next reload.
- **One mirror per exchange at a time.** Accepting from Messages fires the
  live mirror and then reloads the member's exchanges, which starts the
  repair a moment later. hREA keeps every record it is given, so a second
  Agreement would be permanent: `createAgreementFromExchange` lets the
  second caller wait for the first's answer, and a cancellation waits for
  a mirror under way before it closes the Commitments. The close itself runs
  one at a time per exchange, so a cancel and the repair of a cancelled
  exchange never both update from the same revision. Two tabs of the
  same member each keep their own record, so they can still race at boot.
- Both Commitments are checked before the Agreement is written
  (`commitmentProblem`: ids present, a quantity that is a finite number
  above zero, dates that are dates hREA's adapter can carry as an exact
  i64, roughly 1685 to 2255). hREA cannot name what was wrong with an
  input it could not decode, since its zome answers with the input's
  bytes, so the check gives the reason in words, and no Agreement is left
  without Commitments by a refusal the check could have seen. A failed
  mirror is logged with the zome's own sentence where it gave one
  (`reasonOf`).
- **Not repaired**, and listed on the audit page: an exchange either side
  marked done before its mirror landed (the completion was recorded
  without an Agreement), and a mirror that wrote its Agreement and primary
  Commitment but not its reciprocal. A mirror that wrote its Agreement and
  failed on the primary Commitment is repaired with a new Agreement, and
  the empty one stays in hREA. A cancellation whose own close of the
  Commitments failed leaves them open: closing them again from the next
  pass would cost reads every session, and either party may be closing
  them too, so two closes could race and fork a revision.
- **The audit page reads each Commitment's latest revision.** hREA's list
  returns every Commitment's first revision, so read as listed a finished
  one looks open. The audit snapshot reads the latest revisions, and the
  graph marks each Commitment finished, open, or "open, behind R&O" when
  R&O says that side is over (done, or the exchange cancelled). A
  Commitment whose latest revision cannot be read (not arrived yet, or the
  read failed) says "state unread", never open. It costs one zome call per
  Commitment each time the page loads or is refreshed.
- Cross-DHT identity uses chain roots as the join key: refs carry true
  Create-action hashes, resolved by the R&O DHT (`resolve_to_original`),
  never chosen client-side. Link anchors are canonicalised at receipt in
  the zomes (see `tests/sweettest/tests/link_canonicalisation.rs`).

Deviation from the flow above: EconomicEvents are recorded when a party
marks their side done, not conditionally on positive feedback. Reviews
exist as a separate step and do not gate fulfilment. If feedback-gated
events remain a requirement, that is future work and this section
should be updated when it lands.
