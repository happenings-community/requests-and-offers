# Administration Zome Specification

## Overview

The Administration Zome manages system-wide administrative functions, including user verification, status management, and administrative access control. It consists of two parts:

1. Integrity Zome: Defines entry and link types, validation rules
2. Coordinator Zome: Implements business logic and external functions

## Progenitor Pattern

The **network progenitor** is the agent whose public key is embedded in the DNA properties at install time via `progenitor_pubkey`. When the progenitor creates their user profile, they are automatically registered as the first network administrator — no explicit administrator registration call is required.

Key properties:
- The progenitor pubkey is fixed at DNA install time (in `workdir/happ.yaml` and at test setup via `rolesSettings`).
- Auto-registration happens inside `create_user` via a cross-zome call to `add_administrator` in the `administration` coordinator.
- In **production** (progenitor key configured): ONLY the progenitor is auto-registered. Any user who creates a profile before the progenitor receives standard pending status — they are NOT made admin.
- In **dev mode** (no `progenitor_pubkey` set): `create_user` makes nobody administrator; the first administrator claims the seat with `users_organizations::claim_first_administrator` (the "I am creating this network" box on the profile form), allowed only while no administrator is visible.
- The progenitor still receives "pending" status like any other user after `create_user`.
- The progenitor's admin grant can be revoked by another administrator like any other. That removes it from the app's reading of who administers; it does not stop the progenitor key signing a fresh root, which validation accepts. On a keyed network the key is the last word, which is why it is kept offline (`MEMBRANE_MANAGEMENT_OFF_DHT.md`).

### Progenitor Externs

One public function is available in the `administration` coordinator for checking progenitor status:

```rust
// Check if the current calling agent is the network progenitor
pub fn is_progenitor(_: ()) -> ExternResult<bool>
```

> **Note:** `check_if_agent_is_progenitor(agent: AgentPubKey)` was removed in favour of
> `is_progenitor()`. Callers that previously checked another agent's progenitor status
> should use `is_progenitor` from the target agent's own conductor context.

### Administrator Registration

The first administrator is registered automatically when the progenitor calls `create_user` (production mode). In dev mode (no progenitor key configured), nobody is registered by `create_user`: the first administrator claims the seat with `users_organizations::claim_first_administrator`, refused once an administrator is visible (#600). Every later administrator is invited (`invite`) and accepts (`accept_invitation`); `add_administrator` writes only the first administrators (see below).

## Technical Implementation

### 1. Entry Types

#### Status Entry

```rust
pub struct Status {
    pub status_type: String,
    pub reason: Option<String>,
    pub suspended_until: Option<Timestamp>, // when a temporary suspension ends
    /// The admin or steward grant the change rests on, or a coordinator's
    /// Dissolve grant when they close their organisation. Absent only on the
    /// "pending" status an entity's own author writes at creation.
    pub grant: Option<ActionHash>,
    /// The original record of the user or organisation the status belongs to.
    /// Set by the coordinator zome, never the client, and the same on every
    /// revision, so a grant scoped to one organisation can be checked against it.
    pub entity: Option<ActionHash>,
}
```

Status types are defined through an enumeration:

```rust
pub enum StatusType {
    Pending,
    Accepted,
    Rejected,
    SuspendedIndefinitely,
    SuspendedTemporarily,
}
```

### 2. Link Types

```rust
pub enum LinkTypes {
    AllAdministrators,     // Links administrators to entities
    AgentAdministrators,   // Links agents to administrator roles
    StatusUpdates,         // Links status updates
    AllStatuses,          // Global status index
    EntityStatus,         // Links entities to their status
    AcceptedEntity,       // Links accepted entities
    AgentGrants,          // A holder's key to each grant they hold
    AllGrants,            // A role's path to every grant of that role
    GrantRevocations,     // A grant to the revocation that withdraws it
    InvitationsFor,       // An invitee's User record to each invitation made to them
}
```

### 3. Administrator Management

#### Core Functions

##### `add_administrator`

```rust
pub fn add_administrator(input: EntityActionHashAgents) -> ExternResult<bool>
```

Writes the first administrators only, on the progenitor's root: to write a grant the caller must be the network progenitor or, on a network with no progenitor key, the first user while no agent holds a live admin grant. Every later administrator accepts the role from an invitation (see *Invitations* below), and validation refuses an admin or steward grant written by a granter, so an administrator calling this for someone else is refused (stewarding step 2). It writes an admin grant (see *The chain of grants* below) and the roster links for each agent key that does not already hold one, and is idempotent key by key: called for keys that all hold a live admin grant, it writes nothing and returns `true` to any caller.

- To write a grant, requires the caller to be the progenitor, or the first user on a keyless network (above)
- Idempotent: safe to call when already an administrator
- Asks the grants, key by key: a key that already holds a live admin grant is left as it is, and a grant is written for each key that does not (so an administrator whose grant was revoked past the app, whom the roster still lists, can be appointed again)
- Returns `true` when every key holds a live admin grant afterwards, whether or not this call wrote one

##### `remove_administrator`

```rust
pub fn remove_administrator(input: EntityActionHashAgents) -> ExternResult<bool>
```

- Requires a grant that may give the admin role
- Ensures at least one administrator remains, counted from the live admin grants and not from the roster links (a revocation written past the app ends a role without touching the roster, so the two can differ). This is the only honest way an administrator leaves: `revoke_role` and `revoke_roles_of` refuse an admin network grant (`AdminLeavesByRemoval`), so the roster and the grants change together. Two administrators removing each other at the same moment, and a revocation forged by a removed administrator, still can (see *Not closed here*)
- Revokes each agent's admin grant first, which is what ends the role
- Then removes the roster links; one that is already gone is not an error
- Returns success boolean

### Invitations

Roles and memberships are given by consent (stewarding step 2). Someone who could give a role or a membership writes an `Invitation`; the invited person takes it up by writing the grant themselves, or their member link, from each device they accept on. Nobody is added directly, and `grant_role` is gone: network roles come only from the progenitor's root or an accepted invitation.

**The entry.** `Invitation { invitee, offer, grant }`: the invitee's User record (original hash); what is offered, `Offer::Role { role, scope }` (a role, with an organisation's hash for `org_coordinator`) or `Offer::Membership { organization }`; and the inviter's grant, held by the invitation's author. It is never updated. Withdrawing it deletes it, which only the read side sees.

**Accepting.** The accepted grant carries `Authority::Invitation { invitation, device }`, where `device` is the `UserAgents` link from the invited person's User record to the accepting key.

**An invitation is spent once taken up.** Someone removed from an organisation, or from a role, returns only by a new invitation. The app neither lists nor accepts an invitation this device has already taken up, whether the grant or member link it wrote has been revoked or removed since. Validation already refuses a second grant from one invitation on the same chain; for membership the reader counts only the first member link carrying an invitation, so a second one written past the app counts no one.

**An invitation written before a removal is spent with it.** A person may hold several open invitations (two coordinators each invited them, say). Once what an invitation offers is taken from them after it was written (a grant of that role and scope revoked, on any of their devices, or their membership of that organisation removed or left, which also spends a coordinator invitation into it), the invitation is spent: the app neither lists nor accepts it ("That invitation was written before you were removed: returning needs a new one"), and readers count nothing from it, a grant through `consented` and a member link through `removed_since_invited`.

**Consent is followed at most eight invitations deep.** A grant further from the root counts for nothing, so `invite` refuses an invitation whose grant would lie past the limit (`InvitationTooDeep`). Each coordinator handover (one coordinator invites the next and stands down) adds a step, so after at most seven (fewer when the grant that approved the organisation is itself further from the root) its coordinators can no longer invite another; a steward or administrator nearer the root seats the next one.

**Spent invitations cost reads.** Whether a removal has spent an invitation reads, for a role, the invitee's grants of that role and their revocations, and for a membership (or a coordinator role, which is into an organisation too), the organisation's removals. Readers ask it at each invitation up a grant's chain.

##### `invite`

```rust
pub fn invite(input: InviteInput) -> ExternResult<ActionHash>
```

- `InviteInput { invitee, offer }`. Writes the invitation on the caller's grant that may give the offer, and the `InvitationsFor` link from the invitee
- Sends the invitee's devices a remote signal carrying the invitation's hash, best effort: the invitation on the DHT is the delivery
- The organisation calls `invite_member_to_organization` and `invite_coordinator_to_organization` (see [organisations](organizations.md)) use it, and invite only people the network has accepted
- Refuses an invitation whose accepted grant would lie more than eight invitations from the root (`InvitationTooDeep`)

##### `get_my_invitations`

```rust
pub fn get_my_invitations(_: ()) -> ExternResult<Vec<InvitationView>>
```

- The invitations made to the caller that are still open, that this device has not taken up, and that no removal since has spent, each as `{ hash, invitation, inviter, at, organization_name }`. `organization_name` names the organisation a membership, or a role scoped to one, is into, so two invitations from different organisations read differently

##### `accept_invitation`

```rust
pub fn accept_invitation(invitation_hash: ActionHash) -> ExternResult<bool>
```

- Takes up an invitation made to the caller: writes their own grant from it, with the links that go with the role, or their membership link (through `users_organizations`' `accept_membership` or `link_accepted_coordinator`)
- Needs the invitation still open, made to the caller, not already taken up on this device ("You have already taken up that invitation: returning needs a new one") and not spent by a removal since ("That invitation was written before you were removed: returning needs a new one"), and the caller accepted now (not pending, suspended or rejected)

##### `withdraw_invitation`

```rust
pub fn withdraw_invitation(invitation: ActionHash) -> ExternResult<ActionHash>
```

- Deletes an invitation the caller made. A grant already accepted from it stands; one accepted after the withdrawal is not counted

##### `invitation_was_open`

```rust
pub fn invitation_was_open(input: InvitationOpenInput) -> ExternResult<bool>
```

- Whether an invitation was still open at a moment, for `users_organizations`, which counts a member link accepted from an invitation only if it was

##### `recv_remote_signal`

- Receives an invitation's hash, or the news that the agent's status changed, from an inviter or whoever decided the status, permitted by the cap grant in `init`. The hash is a claim, not a fact: the interface takes it only as a cue to read the agent's own invitations or status again. A pending member's status poll slows from 15 seconds to 2 minutes as the fallback

**What validation checks** (`administration_integrity`): an invitation is written by the holder of the grant it names, which may give the offer, never to the `member` role, and into an organisation only on AddMembers; it is never updated, and deleted only by its inviter. `InvitationsFor` runs from the invitee to an invitation written by the link's author, and is never tombstoned. A grant accepted from an invitation is written by its holder, names a real invitation, takes exactly what was offered, carries a device proof that is a `UserAgents` link from the invitee to the holder, and is the first acceptance on that device. An admin or steward grant written by a granter is refused. What validation cannot see is listed in `documentation/architecture/validation.md`: whether the invitation was open, or the inviter's grant unrevoked, when it was accepted. Readers decide that.

#### Query Functions

##### `is_there_an_administrator`

```rust
pub fn is_there_an_administrator(_: ()) -> ExternResult<bool>
```

- Whether any agent holds a live network administrator grant, read from the grants
- `can_claim_first_administrator` and `claim_first_administrator` ask it on a network with no progenitor key, so they and `add_administrator` decide "first" from the same source

##### `get_live_administrator_agents`

```rust
pub fn get_live_administrator_agents(_: ()) -> ExternResult<Vec<AgentPubKey>>
```

- The agents who hold a live network administrator grant, read from the grants, sorted
- Messaging reads it to address a message to the administrators (`role_holders`), because the roster links keep a revoked administrator, can be emptied by anyone, and can list any member: a roster link's rule checks the grant in its tag, not its target

##### `get_all_administrators_links`

```rust
pub fn get_all_administrators_links(entity: String) -> ExternResult<Vec<Link>>
```

- Retrieves all administrator links for entity
- Returns vector of links

##### `check_if_entity_is_administrator`

```rust
pub fn check_if_entity_is_administrator(input: EntityActionHash) -> ExternResult<bool>
```

- Reports whether the entity is on the administrator roster, which is a listing: it stays true after an admin grant is revoked past the app. Whether an agent administers is `check_if_agent_is_administrator`
- Checks administrator links
- Returns boolean status

##### `check_if_agent_is_administrator`

```rust
pub fn check_if_agent_is_administrator(input: EntityAgent) -> ExternResult<bool>
```

- Whether the agent administers the network now
- Answered from the chain of grants, by `can(agent, Administer, network)`, not from the `AgentAdministrators` roster link: one reader for one question. The roster is an index for listing administrators; a roster link is valid whenever its tag carries an admin grant written by the link's author, so read as a permission it could be forged by a removed administrator
- `input.entity` is not read: `"network"` is the only entity administrators have

### 4. Status Management

#### Core Functions

##### `create_status`

```rust
pub fn create_status(input: EntityActionHash) -> ExternResult<Record>
```

- Creates pending status for entity
- Verifies no existing status
- Links it once: `EntityStatus` from the entity to the status's first record, and `AllStatuses` from `"{entity}.status"`. Neither link is ever moved or tombstoned
- Returns status record

##### `update_entity_status`

```rust
pub fn update_entity_status(input: UpdateEntityActionHash) -> ExternResult<Record>
```

- Updates entity's status, on the caller's ChangeStatus grant
- Sets the status's `entity` to the entity's original record, whatever the client sent
- Writes the new status as a revision on the entity's status chain, with a `StatusUpdates` link from the chain's first record; the `EntityStatus` link stays where it is
- An accepted status adds the entity to the `AcceptedEntity` index once; leaving accepted removes nothing (no status link is ever tombstoned)
- Returns updated record

##### `close_organization`

```rust
pub fn close_organization(organization: ActionHash) -> ExternResult<Record>
```

- A coordinator closes their organisation (rulings 32 and 60): its status moves from `accepted` to `archived`, on their Dissolve grant for it
- Refused for anyone without Dissolve for that organisation ("Unauthorized"), and for an organisation that is not accepted: one already closed ("This organisation is already closed"), one suspended ("This organisation is suspended, so it cannot be closed until the suspension is lifted"), so a suspension cannot be buried under a closure. A temporary suspension that has ended still blocks closing until an administrator or steward accepts the organisation again, though its grants and listings already count: closing replaces the latest status, and validation lets a coordinator replace only an accepted one, and one not yet approved ("This organisation is not approved yet, so there is nothing to close: withdraw the proposal instead")
- The organisation stays readable, with its members and history, and leaves the public lists. Reopening it is an administrator's or steward's act: accepting it again through `update_entity_status`

#### Status Query Functions

##### `get_entity_status_link`

```rust
pub fn get_entity_status_link(input: EntityActionHash) -> ExternResult<Link>
```

- The entity's link to the first record of its status chain: the earliest such record that names the entity, as every status reader chooses it
- Returns link or error

##### `get_latest_status_record`

```rust
pub fn get_latest_status_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>>
```

- Gets most recent status record
- Accepts a revision's hash too, resolving it to the chain root first (#229)
- Returns optional record

##### `get_latest_status`

```rust
pub fn get_latest_status(original_action_hash: ActionHash) -> ExternResult<Option<Status>>
```

- Gets most recent status entry
- Returns optional status

##### `get_latest_status_record_for_entity`

```rust
pub fn get_latest_status_record_for_entity(input: EntityActionHash) -> ExternResult<Option<Record>>
```

- Gets entity's latest status record
- Returns optional record

##### `get_latest_status_for_entity`

```rust
pub fn get_latest_status_for_entity(input: EntityActionHash) -> ExternResult<Option<Status>>
```

- Gets entity's latest status entry
- Returns optional status

#### Status Management Functions

##### `suspend_entity_temporarily`

```rust
pub fn suspend_entity_temporarily(input: SuspendEntityInput) -> ExternResult<bool>
```

- Temporarily suspends entity
- Sets suspension duration
- Returns success boolean

##### `suspend_entity_indefinitely`

```rust
pub fn suspend_entity_indefinitely(input: SuspendEntityInput) -> ExternResult<bool>
```

- Indefinitely suspends entity
- Returns success boolean

##### `unsuspend_entity_if_time_passed`

```rust
pub fn unsuspend_entity_if_time_passed(input: UpdateInput) -> ExternResult<bool>
```

- Checks suspension duration
- Auto-unsuspends if time passed
- Returns success boolean

##### `unsuspend_entity`

```rust
pub fn unsuspend_entity(input: UpdateInput) -> ExternResult<bool>
```

- Manually unsuspends entity
- Returns success boolean

#### Accepted Entity Management

##### `create_accepted_entity_link`

```rust
pub fn create_accepted_entity_link(input: EntityActionHash) -> ExternResult<bool>
```

- Creates link for accepted entity
- Returns success boolean

##### `get_accepted_entities`

```rust
pub fn get_accepted_entities(entity: String) -> ExternResult<Vec<Link>>
```

- The entities of a type accepted now, one link each. The `AcceptedEntity` index records every entity ever accepted and is never tombstoned, so each entity in it is asked its status
- Returns vector of links

##### `check_if_entity_is_accepted`

```rust
pub fn check_if_entity_is_accepted(input: EntityActionHash) -> ExternResult<bool>
```

- Whether the entity's latest status is accepted, read from its status chain (not from the index)
- Returns boolean status

### 5. Access Control

- Administrator functions require administrator privileges
- Status management restricted to administrators
- Status queries available to all users
- Entity acceptance management restricted to administrators

## The chain of grants

An act of authority in this zome is a **role act**: a record that names the grant its author holds for it, written only by that holder. Listings, service types, mediums of exchange, organisation edits, membership links, interests and agreements are role acts too, checked by their own zomes against the same grants (see each zome's page). The grants form a chain that validation walks one step up with `must_get_valid_record`, so every peer reaches the same verdict.

### Entries

- **`RoleGrant`** `{ role, holder, scope, authority }`. `role` is `admin`, `member`, `org_coordinator` (scoped to an organisation) or `steward` (only on a network with the stewarding module). `authority` is either `Progenitor { signature }` — the progenitor key's signature over the grant's body, admitted for `admin` only — or `Grant(hash)`: a grant above it whose holder wrote this one and whose role may grant this role in this scope (`utils::grants::may_grant`).
- **`Invitation`** `{ invitee, offer, grant }`: an offer of a role or a membership; see *Invitations* above. A grant taken up from one has `authority` `Invitation { invitation, device }`, written by its own holder.
- **`RoleRevocation`** `{ grant, authority, reason }`: withdraws a grant. Written by the holder of a grant that could have given the role. The grant stands as a record; `can` treats it as withdrawn.

Grants and revocations are records: never updated, never deleted. The only way to end a grant is a revocation.

### Index links

| Link | From → to | Rule |
|---|---|---|
| `AgentGrants` | holder's key → grant | written by the granter; tag carries the grant's hash |
| `AllGrants` | `grants.{role}` path → grant | written by the granter; tag carries the grant's hash |
| `GrantRevocations` | grant → revocation | written by the revoker; the target is a `RoleRevocation` entry of this zome, checked by entry type and not by shape, and names the grant the link starts at |

`can` reads `AgentGrants` and `GrantRevocations`; `AllGrants` is the register by role, read to count the live administrators, to address a message to them (`get_live_administrator_agents`) and to list a role's grants. **None of the three is ever tombstoned**: a tombstone on a holder's index would hide their grant from every reader, and one on a revocation link would bring a revoked grant back. No coordinator tombstones them. The administrator roster links `AllAdministrators` / `AgentAdministrators` are never tombstoned either. `remove_administrator` revokes the grants and leaves the links; `get_all_administrators_links` lists only people with an unrevoked admin grant on one of their keys (a suspended administrator stays listed), and `can` does not read the roster.

### Reading authority

`can(agent, ability, scope)` returns the agent's live grant that covers the ability, or none: it reads the holder's `AgentGrants` index, leaves out any grant that has been revoked or whose record it cannot fetch, and checks `grant_covers`. Coordinators call `require` before a write and put the grant on the record; integrity checks the record with `check_act`, which reloads the grant and confirms its holder is the author and its role covers the ability.

**A grant counts only while its holder, and its organisation, are accepted** (stewarding step 4, rulings 59 and 60). `can` leaves out every grant of a holder whose profile is not accepted (their oldest profile, so a second one cannot help), and a grant scoped to an organisation while the organisation is not accepted; a temporary suspension whose end has passed counts as accepted. Nothing is revoked, so reinstating the person or reopening the organisation restores the grants as they were. The same rule decides the administrator roster (messaging's addressing, the last-administrator guard). Readers that say what someone holds (revoking, issuing member grants, the invitations list, `get_agent_grants`) see every grant. The first administrator's own profile is accepted in the call that seats them, on the grant just written, and the first-administrator seat on a keyless network opens only while no administrator has ever been seated. Because a grant stops counting when its holder's profile does, a status change that would leave no counting administrator is refused ("This would leave the network with no administrator"): the last administrator cannot be rejected or suspended, by anyone, themselves included.

**An act counts only if its author counted when they wrote it** (ruling 61). `counted_at(grant, author, timestamp)` asks, as of the act's own timestamp: the grant was the author's and unrevoked, consented to up the chain, and its holder and organisation accepted (the status in effect then is the newest revision written at or before it). Readers that show the result of acts use it: an organisation's profile and a listing show their newest revision that passes, and an invitation written while its inviter was not in standing confers nothing. Other zomes ask through `grant_counted_at`, `entity_accepted_then` and `agent_accepted_then`.

**Revocation is checked on the read side only, and it is a record, not a wall.** Validation can prove a grant exists; it cannot prove that no revocation names it. So a record written while a grant was live stays valid after the grant is revoked, and a holder whose grant has been revoked can still, with a modified client, write records that pass validation. `can` leaves out a grant that has itself been revoked, which is what an honest client asks before every gated write. It does not ask whether the grant *beneath* a grant was revoked: what a holder gave while they held a role stands when they lose it (removing a role never undoes past acts), and by the same reading a grant they write afterwards with a modified client, resting on their revoked one, is valid and is returned once they index it. A revocation records who was removed, by whom and when, for every honest reader and for the people who run the network; it does not stop a modified client. The case `a_removed_administrator_with_a_modified_client` shows the limit, so it is seen and not discovered.

The remedy for a removed holder who goes on acting is with people, not with this zome: the graduated response of the stewarding module, where removal needs a second signature, and the founder's key as the last resort (beta 1).

A grant record `can` cannot fetch counts as not held: `can` answers from the agent's grants it can read, and `get_agent_grants` leaves the record out. An `AgentGrants` link only validates once its grant does, so such a grant is valid and simply out of this node's reach; leaving it out can only find fewer powers, never more. Before #646 one such record failed every check the agent made, and the interface read that as having no profile. The readers that revoke or decide whether to write a grant still treat it as an error, not a refusal, so the caller hears that the question could not be answered: `revoke_all` (and so suspension), the last-administrator count, `issue_member_grants`, and the two granting decisions, the authority a new grant rests on and whether `add_administrator` writes an admin grant (`can_local_strict`). Inviting an organisation coordinator asks the lenient `can` whether the person already coordinates; accepting writes the grant from the invitation, once per device, which validation enforces. Counting administrators refuses in the same way: `is_there_an_administrator` does, and so do `can_claim_first_administrator` and `claim_first_administrator` on a network with no key: a newcomer whose node can see an admin grant's index link and not yet the grant itself is told to try again, where the roster count it replaces fetched nothing. `get_live_administrator_agents` reads the same way, so a `send_role_message` to the administrators fails in the same window, where the roster read it replaces fetched only links.

**Not closed here, and open for beta 1** (they matter on a network with a progenitor key; without one a modified client can write itself a root and needs none of them):

- **A revocation is believed whoever wrote it.** `can` treats any valid `GrantRevocations` link as a revocation, and a revocation is valid whenever its author holds a grant record that could have given the role, live or not. So an administrator who has been removed can still, with a modified client, revoke another administrator's grant. Two administrators who each claim to have removed the other first cannot be ordered from the records alone; it needs a rule for who may remove whom (a second signature, or the founder's key as arbiter).
- **A status is read from its chain, not from the grants on it:** the newest revision is the status, so a revision forged by an administrator who has been removed or suspended (valid, as validation sees neither a revocation nor a status) is honoured on read: the readers do not judge the revisions of a status chain by their author's standing, since that judgement walks back through every status it depends on and has no bound. One case is closed in validation: nobody accepts their own profile or gives it a temporary suspension, which lapses into accepted, except the network's first administrator on the root grant (`a_suspended_administrator_cannot_reinstate_themselves`; the app refuses it too, `an_administrator_cannot_suspend_their_own_profile_for_a_while`). Validation sees the profile's own author, so another device of the same person, a removed administrator reinstating someone else, and a suspended root administrator stay inside this limit. The remedy for those is the stewarding module's second signature.
- **"Newest" is by each revision's own timestamp,** which its author writes. Administrators whose clocks disagree can see a later decision read as older; following which revision each one updates would not depend on clocks. Holochain's system validation does not bound how far ahead an action may be dated, so a revision dated deliberately ahead by a modified client, including one whose grant has since been revoked, stays newest until a revision dated later still is written. Status revisions are read as written (the November settlement), so no reader discounts it; the catalogue's reader does (`utils::grants::latest_counted_revision`, see `service_types.md` and `mediums_of_exchange.md`).

### The root

With a `progenitor_pubkey` in the DNA properties, a root (`Authority::Progenitor`) grant is accepted only when its author **is** the progenitor and the signature verifies against the progenitor key — both, because the signature covers only the body, and a signed body written again by someone else would be a second grant that no revocation names. With no key configured (development, Sweettest, and the alpha 2 release, whose manifest carries `null`), the root is accepted from any author: a network without a key is a different network from one with it, since the properties are part of the DNA hash. On such a network the chain of grants records who did what; it does not stop a modified client from writing itself a root.

## Integrity Validation

The integrity zome's `validate` callback dispatches every `FlatOp` for the zome's entries and links. Authorisation is checked **in validation**, not only in the coordinator: a status past `pending`, a grant, a revocation and each roster link carry the grant they rest on, read with `must_get_valid_record`: `check_act` for a status and an `AcceptedEntity` link, `load_grant` for the others.

### Design note: HDI vs HDK

Integrity zomes use `hdi::prelude::*`, which exposes `must_get_*` but not `get_links`. That is why authority is carried **on the record** as a grant hash rather than looked up: validation can `must_get_valid_record` a hash it is given, deterministically on every peer, but cannot ask "is this agent an administrator right now?". The coordinator still checks `require` first, so an honest client gets a clear refusal before writing; the validator is what a modified client meets.

### What the integrity zome validates

| Operation | Integrity guarantee |
|-----------|---------------------|
| Create any `Status` | names its entity; a `pending` status is written by the entity's own author |
| Update a `Status` | keeps the entity of the status it replaces |
| Create or update a `Status` to `accepted` or `suspended temporarily` | not on a profile its author wrote, unless it carries a root grant (the first administrator's seat) |
| Create `Status` past `pending`, or update any `Status` | carries a grant covering `ChangeStatus`, held by the author; or, for a move from `accepted` to `archived`, a Dissolve grant for the entity, held by the author (a coordinator closing their organisation) |
| Delete `Status` | refused |
| Create `RoleGrant` | role available on this network; scope fits the role; authority is a valid root or a grant above it held by the author that may grant this role |
| Create `RoleRevocation` | names a grant held by the author that may grant the revoked role |
| Update or delete `RoleGrant` / `RoleRevocation` | refused, on the record op and on the op the original's authorities receive |
| Create `AgentGrants` / `AllGrants` | written by the granter; tag names the grant, which is also the target; an `AgentGrants` link starts at the grant's holder (the base of an `AllGrants` link is not checked) |
| Create `GrantRevocations` | written by the revoker; target is a `RoleRevocation` by entry type; base is the grant it names |
| Delete `AgentGrants` / `AllGrants` / `GrantRevocations` | refused |
| Create `AllAdministrators` / `AgentAdministrators` | tag carries an admin grant written by the link's author; an `AgentAdministrators` link starts at that grant's holder |
| Create `EntityStatus` | points at a status's first record, which names the link's base entity, and is written by that status's author |
| Create `AllStatuses` | points at a status's first record |
| Create `AcceptedEntity` | tag carries a `ChangeStatus` grant (admin or steward) held by the author; points at an entity's original record |
| Create `StatusUpdates` | from a status's first record to a revision on the same chain (`check_update_link`), written by that revision's author |
| Delete `EntityStatus` / `AcceptedEntity` / `AllStatuses` / `StatusUpdates` | refused: a status is read from its chain of records |

Forged-client coverage lives in `tests/sweettest/tests/grants.rs` and, for the status links, `tests/sweettest/tests/link_rules.rs` (another member's acceptance linked into a chain; a revision relinked by someone else; a second chain; links to a revision or from another entity; the four tombstones). One conductor carries the `forge` zome and writes past the coordinator. `grants.rs` covers: a status is never deleted; the root on a keyed and a keyless network; a steward grant without the stewarding module; the grant indexes are never tombstoned; a grant is never updated, by its holder or its issuer; a status change carries a grant its author holds; a revocation link points at a real revocation; the create rules of the grant indexes and the administrator roster (written by the granter, from the holder, tag and target the same grant, the right role); the four rules for who may write a grant (borrowed authority, a member granting, a scope on an admin grant, the progenitor's signature on anything but an admin grant); a forged roster link gives no permission, and, in the same case, the stated limit: a removed administrator's fresh grant is returned by `can`; the last administrator, counted from the grants, and `revoke_role` and `revoke_roles_of` refusing an admin network grant; a removal leaving the roster links and taking the person off the roster, with tombstones of both roster links refused (`removing_an_administrator_leaves_their_roster_links_and_takes_them_off_the_roster`); a second appointment after a revocation written past the app; a new user registering as a plain member, the roster's tombstones refused (`a_new_user_registers_as_a_member_and_the_roster_cannot_be_emptied`); and, through the honest calls, an administrator removing the one who appointed them. From #378, in the same file: a request, an offer and an interest carry the member grant their author holds; a listing is changed by its author or an administrator; a service type and a medium of exchange are changed on an admin grant only; a revoked grant still validates and the app refuses its holder; approval makes the creator coordinator, of that organisation only, and once; an organisation is deleted by a coordinator alone and by nobody outside it; an update link is never deleted and points at a real update by its author. An agreement's grant is in `exchanges_attacks.rs`, through the exchanges probe. The ops an update or a delete sends to the original's authorities, and a delete of an entry that is not this zome's, are unit tests in `administration_integrity` (`record_op_tests`), because a conductor refuses its own commit on the record op first and a Sweettest never reaches the other. Not covered by any test, honest or forged: the refusals inside `validate_role_revocation` (the revoker does not hold the authority, may not revoke), the two refusals of `validate_grant_revocation_link` about its author and its base, forged creates of `AllAdministrators`, and an `AcceptedEntity` link with no grant.

### Calls for other zomes

- **`revoke_roles_of`** `{ holder, role, scope, reason } -> usize`: withdraws every live grant of one role an agent holds in a scope, and returns how many. The organisations zome calls it when a coordinator is removed or an organisation is deleted. Each revocation is checked as `revoke_role` checks it, so the caller needs a grant that could have given the role. Refuses `admin` with no scope (`AdminLeavesByRemoval`): an administrator leaves only by `remove_administrator`.
- **`revoke_role`** `{ grant, reason } -> ActionHash`: revokes one grant, on a grant of the caller's that could have given the role, and links the revocation from the grant. Refuses an admin network grant (`AdminLeavesByRemoval`, "An administrator leaves only by remove_administrator"), so the administrator roster and the admin grants are only changed together. Validation still accepts such a revocation, which is how the forged-client tests write one past the app.

### What a status change issues

`update_entity_status` writes more than the status:

- **A member accepted**: a `member` grant for each of the member's agents that does not hold a live one, resting on the approver's grant. Any other status revokes them.
- **An organisation approved for the first time**: an `org_coordinator` grant for its creator (the key that created it, and any other agent of the same member), scoped to the organisation and resting on the approver's grant, then the member and coordinator links, each carrying the approver's grant in its tag. The role is issued by the administrator or steward who approves; nobody holds it before.

  Once only. A later move to accepted, such as the return from a suspension, writes nothing if the creator was ever granted the role for that organisation, by a grant still live or one since revoked. A creator who stood down or was removed stays out until a coordinator adds them again. Suspending an organisation does not revoke its coordinators' grants.

  "Ever granted" is the whole test, so a creator who accepted the role from an invitation before approval leaves approval nothing to do, links included.

### Status Entry Validation

`validate_status` enforces that:
- Status type must be one of the defined `StatusType` variants.
- Suspended statuses must include a reason.
- Temporarily suspended statuses must include a `suspended_until` timestamp; indefinitely suspended ones must not.
- A `suspended_until` must be after the moment the action writing it was made, measured from that action's own timestamp. It is a typed `Timestamp` (microseconds), never text, so a reader has nothing to parse.
- Any status other than the author's own initial `pending`, and every update, carries a `ChangeStatus` grant held by its author.

## Usage Examples

### Administrator Management

```rust
// Register the first administrator (progenitor auto-registration via create_user,
// or the first user on a network with no progenitor key). Every later
// administrator is invited (`invite`) and accepts (`accept_invitation`).
let input = EntityActionHashAgents {
    entity: "network".to_string(),
    entity_original_action_hash: hash,
    agent_pubkeys: vec![agent_key],
};
add_administrator(input)?; // idempotent — safe to call even if already admin
```

### Status Management

```rust
// Create entity status
let status = create_status(entity_hash)?;

// Suspend temporarily
let suspend_input = SuspendEntityInput {
    entity,
    entity_original_action_hash: hash,
    status_original_action_hash: status_hash,
    status_previous_action_hash: prev_hash,
    reason: "Violation".to_string(),
    duration: Some(Duration::days(7)),
};
suspend_entity_temporarily(suspend_input)?;

// Check and unsuspend
unsuspend_entity_if_time_passed(update_input)?;
```
