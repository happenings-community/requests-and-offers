# Users Organizations Zome Specification

## Overview

The Users Organizations Zome manages user profiles, agent relationships, and profile status within the system. It consists of two parts:

1. Integrity Zome: Defines entry and link types, validation rules
2. Coordinator Zome: Implements business logic and external functions

## Coordinator externs

Every `#[hdk_extern]` in `zomes/coordinator/users_organizations/src/user.rs`, `zomes/coordinator/users_organizations/src/administration.rs`, `zomes/coordinator/users_organizations/src/lib.rs`, with its signature.

```rust
pub fn create_user(input: User) -> ExternResult<Record>
pub fn can_claim_first_administrator(_: ()) -> ExternResult<bool>
pub fn claim_first_administrator(_: ()) -> ExternResult<bool>
pub fn get_latest_user_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>>
pub fn get_latest_user(original_action_hash: ActionHash) -> ExternResult<User>
pub fn get_agent_user(author: AgentPubKey) -> ExternResult<Vec<Link>>
pub fn get_user_agents(user_original_action_hash: ActionHash) -> ExternResult<Vec<AgentPubKey>>
pub fn update_user(input: UpdateUserInput) -> ExternResult<Record>
pub fn get_all_users(_: ()) -> ExternResult<Vec<Link>>
pub fn get_user_status_link(user_original_action_hash: ActionHash) -> ExternResult<Option<Link>>
```

Callbacks the conductor runs, and the remote-signal entry point:

```rust
pub fn init(_: ()) -> ExternResult<InitCallbackResult>
#[hdk_extern(infallible)]
pub fn post_commit(committed_actions: Vec<SignedActionHashed>)
```

## Technical Implementation

### 1. Entry Types

#### User Entry

```rust
#[hdk_entry_helper]
pub struct User {
    /// The full name of the user
    pub name: String,

    /// Display name for the user
    pub nickname: String,

    /// User's biographical information (supports markdown, rendered on frontend with `marked` + `DOMPurify`)
    pub bio: String,

    /// Optional profile picture (serialized)
    pub picture: Option<SerializedBytes>,

    /// User type: 'advocate' or 'creator'
    pub user_type: String,

    /// Contact information
    pub email: String,
    pub phone: Option<String>,

    /// Location details
    pub time_zone: String,
    pub location: String,
}
```

### 2. Link Types

```rust
pub enum LinkTypes {
    UserUpdates,    // Links user profile updates
    AllUsers,       // Global user index
    MyUser,         // Agent to user profile link
    UserStatus,     // User to status link
    UserAgents,     // User to agent link
}
```

### 3. Profile Management

#### Core Functions

##### `create_user`

```rust
pub fn create_user(input: User) -> ExternResult<Record>
```

- Creates new user profile
- Verifies no existing profile for agent
- Creates necessary links:
  - AllUsers link for global index
  - MyUser link from agent to profile
  - UserAgents link from profile to agent
  - UserStatus link to initial status
- **Progenitor side-effect**: if the calling agent is the network progenitor AND a `progenitor_pubkey` is configured in DNA properties, they are automatically registered as the first network administrator via a cross-zome call to `add_administrator` in the `administration` coordinator. In dev mode (no progenitor key set), nobody is registered: the first administrator calls `claim_first_administrator` (#600).
- Returns created profile record

##### `can_claim_first_administrator`

```rust
pub fn can_claim_first_administrator(_: ()) -> ExternResult<bool>
```

- True when no progenitor key is configured and no agent holds a live administrator grant, as far as the caller's node can see
- The profile form shows the "I am creating this network" box only while it is true; a node that has not synced can see true on a network that has an administrator, so the box is unticked by default

##### `claim_first_administrator`

```rust
pub fn claim_first_administrator(_: ()) -> ExternResult<bool>
```

- Makes the caller the first administrator of a network with no progenitor key, through `add_administrator` (#600)
- Refuses with `UsersError::ProgenitorKeyConfigured` on a keyed network, `UsersError::AdministratorAlreadyExists` once an administrator is visible, and `UsersError::UserProfileRequired` before the caller has a profile
- Closes the accident (a joiner made administrator by a profile), not a modified client writing itself a root grant on a keyless network, which only a progenitor key prevents

##### `update_user`

```rust
pub fn update_user(input: UpdateUserInput) -> ExternResult<Record>
```

- Updates existing user profile
- Verifies update permissions
- Creates update links
- Returns updated profile record

#### Profile Retrieval

##### `get_all_users`

```rust
pub fn get_all_users(_: ()) -> ExternResult<Vec<Link>>
```

- The `AllUsers` links, administrator only

##### `get_user_status_link`

```rust
pub fn get_user_status_link(user_original_action_hash: ActionHash) -> ExternResult<Option<Link>>
```

- The user's first `UserStatus` link, or `None`

##### `get_latest_user_record`

```rust
pub fn get_latest_user_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>>
```

- Retrieves most recent profile record
- Accepts a revision's hash too, resolving it to the chain root first (#229)
- Follows update links
- Returns optional record

##### `get_latest_user`

```rust
pub fn get_latest_user(original_action_hash: ActionHash) -> ExternResult<User>
```

- Retrieves most recent profile entry
- Returns user data or error

##### `get_agent_user`

```rust
pub fn get_agent_user(author: AgentPubKey) -> ExternResult<Vec<Link>>
```

- Retrieves user profile links for agent
- Returns vector of MyUser links

##### `get_user_agents`

```rust
pub fn get_user_agents(user_original_action_hash: ActionHash) -> ExternResult<Vec<AgentPubKey>>
```

- Retrieves agents associated with profile
- Returns vector of agent public keys

### 4. Validation Rules

#### Profile Validation

```rust
// users_organizations_integrity, not a zome call
pub fn validate_user(user: User) -> ExternResult<ValidateCallbackResult>
```

- Requires a non-empty name
- Validates user type ('advocate' or 'creator')
- Verifies picture format if present
- Validates email address format

#### Delete Prevention

```rust
pub fn validate_delete_user(
    _action: Delete,
    _original_action: TypedAction<EntryCreationData>,
    _original_user: User,
) -> ExternResult<ValidateCallbackResult>
```

- Prevents profile deletion
- Returns Invalid result

#### Identity Link Validation

`UserAgents` and `MyUser` decide who a member is: `get_user_agents` reads `UserAgents`, and `send_message` encrypts a copy of every message to each key it returns, while `get_agent_user` reads `MyUser`.
The integrity zome therefore checks both links, so a modified client cannot write them for someone else.

- A `UserAgents` link must start at a User's original create record, and only that User's author may create it ("only a User's author may link agents to it"). A revision does not count, since integrity does not tie an update's author to the original's; neither does an entry hash or any other record.
- A `UserAgents` link must point to its author's own key ("a UserAgents link must point to its author's own key"), so every `UserAgents` link points to the User's author. A second device for the same member needs a rule of its own later (for instance a proof signed by the first key); until then it cannot be linked.
- A `MyUser` link must start at its author's own agent key ("a MyUser link must start at its author's own key").
- A `MyUser` link must point to the original create of a User its author wrote ("a MyUser link must point to a User its author wrote").
- Neither link is ever deleted, by anyone ("UserAgents and MyUser links are never deleted"), as the validation doctrine says of these links.

Tested in `tests/sweettest/tests/users_link_attacks.rs`, which writes the forged links through the test-only `users_probe` zome.
Adding these rules changed the DNA hash.

### 5. Access Control

- Profile creation limited to one per agent
- Profile updates restricted to profile owner
- Profile queries available to all users
- Profile deletion not allowed
- `UserAgents` and `MyUser` links written only by the User's own author (see Identity Link Validation)

### 6. Integration Points

#### With Administration Zome

- Status management
- Profile verification
- Administrative actions

#### With Organization Management

- Organization membership
- Project participation
- Resource association

## Usage Examples

### Profile Creation

```rust
let user = User {
    name: "John Doe".to_string(),
    nickname: "JD".to_string(),
    bio: "Holochain Developer".to_string(),
    picture: None,
    user_type: "creator".to_string(),
    email: "john@example.com".to_string(),
    phone: None,
    time_zone: "UTC+0".to_string(),
    location: "Global".to_string(),
};
let record = create_user(user)?;
```

### Profile Update

```rust
let input = UpdateUserInput {
    original_action_hash: original_hash,
    previous_action_hash: previous_hash,
    updated_user: updated_profile,
};
let new_record = update_user(input)?;
```

### Profile Retrieval

```rust
// Get agent's profile
let links = get_agent_user(agent_key)?;
if let Some(link) = links.first() {
    let user = get_latest_user(link.target.clone().into())?;
}

// Get profile's agents
let agents = get_user_agents(profile_hash)?;
```
