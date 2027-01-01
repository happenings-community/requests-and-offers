# Organizations Zome Specification

## Overview

The Organizations Zome manages organization profiles and their relationships with users within the system. It consists of two parts:

1. Integrity Zome: Defines entry and link types, validation rules
2. Coordinator Zome: Implements business logic and external functions

## Technical Implementation

### 1. Entry Types

#### Organization Entry

```rust
#[hdk_entry_helper]
pub struct Organization {
    /// The organisation's official name ("Organisation name"). Required, and never
    /// changes once written (rulings 30, 58): validation cannot see an approval, so
    /// it is fixed from creation, and a proposal is renamed by withdrawing it and
    /// proposing again. After approval a new name is a new organisation
    pub name: String,

    /// Organization's vision and mission statement (supports markdown, rendered on frontend with `marked` + `DOMPurify`)
    pub description: String,

    /// Also known as, or trading as (#107). Optional and editable
    #[serde(default)]
    pub also_known_as: Option<String>,

    /// Optional organization logo (serialized)
    pub logo: Option<SerializedBytes>,

    /// Contact email for the organization
    pub email: String,

    /// Related URLs (website, social media, etc.)
    pub urls: Vec<String>,

    /// Organization's location
    pub location: String,

    /// The grant an update rests on, held by its author: a coordinator grant for
    /// this organisation, or an admin grant. Absent on creation and on an update
    /// by the organisation's creator before it is first approved. Set by the
    /// coordinator zome, never taken from the client.
    #[serde(default)]
    pub grant: Option<ActionHash>,
}
```

### 2. Link Types

```rust
pub enum LinkTypes {
    AllOrganizations,          // Global organization index
    OrganizationStatus,        // Links organization to status
    UserOrganizations,         // Links users to organizations
    OrganizationMembers,       // Links organizations to members
    OrganizationCoordinators,  // Links organizations to coordinators
    OrganizationUpdates,       // Links organization updates
    OrganizationContacts,      // Links organization to contact person (tag = grant, then role)
    OrganizationRemovals,      // Links organization to each Removal record
}
```

#### Removal Entry

```rust
pub struct Removal {
    pub link: ActionHash,           // the member, coordinator or contact link ended
    pub grant: Option<ActionHash>,  // the remover's grant; none when leaving
    pub device: Option<ActionHash>, // when leaving: the leaver's UserAgents link
    pub reason: Option<String>,     // at most 500 bytes
}
```

An organisation's member, coordinator and contact links are never tombstoned (stewarding step 2). A `Removal` ends one: readers leave a link out once a removal names it, and someone invited back counts again from their new link. A removal counts only if it is a leaving, with the leaver's device proof, or if the remover's grant still stood when it was written: validation sees only that the grant covered the act, so a former coordinator's removal on their revoked grant is valid and ends nothing. A contact link likewise counts only on a ManageOrganisation grant that stood when it was written.

### 3. Organization Management

#### Core Functions

##### `create_organization`

```rust
pub fn create_organization(organization: Organization) -> ExternResult<Record>
```

- Creates new organization profile
- Verifies agent has user profile
- Creates necessary links:
  - AllOrganizations link for global index
  - OrganizationStatus link to initial status
  - UserOrganizations link from creator, so the applicant finds their proposal while it is pending
- Writes no member or coordinator link. An organisation is a proposal until it is approved, and approval is what makes its creator a member and its coordinator (see "Roles and grants" below)
- Returns created organization record

##### `update_organization`

```rust
pub fn update_organization(input: UpdateOrganizationInput) -> ExternResult<Record>
```

- Updates existing organization profile. Everything but `name` may change; a new name is refused ("An organisation's name never changes"), by validation, whoever writes it
- Its creator edits a proposal with no grant until it has ever had a coordinator (`ever_had_a_coordinator`): that is, until it is first approved. Losing every coordinator later does not reopen it. From then on every edit, the creator's included, needs a coordinator grant for it or an admin grant, which the zome writes into the update's `grant` field. A creator who has stood down or been removed as coordinator no longer edits it
- Creates update links
- Returns updated organization record

##### `delete_organization`

```rust
pub fn delete_organization(organization_original_action_hash: ActionHash) -> ExternResult<ActionHash>
```

- Withdraws a proposal: only its creator, and only while it has never had a coordinator, which means it was never approved. Anyone else is refused ("Only its creator withdraws an organisation, and only before it is approved"). The edit page offers "Withdraw proposal" only while the organisation is pending or rejected and has no coordinator, never for an approved one whose last coordinator was removed (`isWithdrawableProposal`)
- **An approved organisation is never deleted** (ruling 32), not by its coordinators, a steward or an administrator. Its coordinators close it instead (`close_organization` in the administration zome: status `archived`), and an administrator or steward reopens it; an administrator or steward ends it by suspension. While it is out, closed or suspended, its listings leave the public lists and can only be removed (see the offers and requests specs).
- Validation refuses a delete of an `Organization` by anyone but its creator. It cannot see an approval, so the app's check is what stops a creator deleting an approved organisation
- Deletes the proposal's record and tombstones none of its links (#234): its status link, its entry in the list of all organisations and the creator's `UserOrganizations` pointer stay, and readers leave a withdrawn organisation out. A proposal has no members or coordinators; the clean-up that would revoke their grants stays until step 4 replaces it
- Revokes the coordinator grants of everyone on its coordinator links, the caller's own last. A coordinator grant with no coordinator link behind it (an acceptance whose links were never written, or one written by a modified client) is not found, and stays
- Returns the hash of the delete action

#### Organization Retrieval

##### `get_latest_organization_record`

```rust
pub fn get_latest_organization_record(original_action_hash: ActionHash) -> ExternResult<Option<Record>>
```

- Retrieves most recent organization record
- Accepts a revision's hash too, resolving it to the chain root first (#229)
- Follows update links
- Returns optional record

##### `get_latest_organization`

```rust
pub fn get_latest_organization(original_action_hash: ActionHash) -> ExternResult<Organization>
```

- Retrieves most recent organization entry
- Returns organization data or error

### 4. Member Management

#### Core Functions

##### `invite_member_to_organization`

```rust
pub fn invite_member_to_organization(input: OrganizationUserInput) -> ExternResult<ActionHash>
```

- Invites an accepted person to be a member, on the caller's AddMembers grant for the organisation (its coordinators, stewards, administrators); the organisation must be accepted
- Refuses someone already a member (`AlreadyMember`)
- Returns the invitation's hash. They become a member when they accept, through `administration`'s `accept_invitation`

##### `accept_membership`

```rust
pub fn accept_membership(input: AcceptedInput) -> ExternResult<bool>
```

- Called by `accept_invitation`: writes the caller's own member link, its tag carrying the invitation and the caller's device proof, and their own `UserOrganizations` pointer

##### `remove_organization_member`

```rust
pub fn remove_organization_member(input: OrganizationUserInput) -> ExternResult<bool>
```

- Removes member from organization
- Needs a RemoveMembers grant for the organisation, and an accepted organisation
- Refuses a member who is a coordinator (`AlreadyCoordinator`: remove the role first) and the last member
- Writes a `Removal` for each of the member's counted links, carrying the caller's grant: someone can hold more than one (the app writes one per person, but a second device can accept a coordinator invitation before it sees the membership), and any left would keep them a member. A link that reaches the remover's node only later is not named, and counts if it stands on its own. The member's own `UserOrganizations` pointer stays (#234); readers leave the organisation out
- Returns `true`
- Ends the contact link the same way if the removed member is the contact person

##### `leave_organization`

```rust
pub fn leave_organization(original_action_hash: ActionHash) -> ExternResult<bool>
```

- Allows member to leave organization
- A coordinator first stands down through `remove_organization_coordinator`, whose removal carries their own coordinator grant. Each of their member links, and the contact link, is then ended by a `Removal` carrying no grant but the caller's device proof
- A coordinator cannot leave as the last coordinator (`LastCoordinator`)
- Their `UserOrganizations` pointer stays (#234); readers leave the organisation out
- The last member leaving deletes the organisation only while it is a proposal its creator may still withdraw. An organisation that has had a coordinator stays, with no members, for a steward or administrator to close: its last coordinator can be removed by one of them, so the last member can be someone who no longer coordinates
- Returns success boolean

#### Query Functions

##### `get_organization_members`

```rust
pub fn get_organization_members(organization_original_action_hash: ActionHash) -> ExternResult<Vec<User>>
```

- Retrieves all organization members
- Returns vector of user entries

##### `get_user_organizations`

```rust
pub fn get_user_organizations(user_original_action_hash: ActionHash) -> ExternResult<Vec<Organization>>
```

- Retrieves the organisations a user belongs to now, and their own proposals that never had a coordinator; `get_user_organizations_links` returns the same as links, one per organisation, and is what the interface reads
- `UserOrganizations` pointers are never tombstoned (#234): this read leaves out an organisation the user left or was removed from (its membership ended by a `Removal`) and one that was withdrawn (its record deleted)
- `get_all_organizations_links`, for an administrator, leaves out a withdrawn organisation too; its `AllOrganizations` link stays

##### `is_organization_member`

```rust
pub fn is_organization_member(input: OrganizationUserInput) -> ExternResult<bool>
```

- Verifies if user is member
- Returns boolean status

### 5. Coordinator Management

#### Core Functions

##### `invite_coordinator_to_organization`

```rust
pub fn invite_coordinator_to_organization(input: OrganizationUserInput) -> ExternResult<ActionHash>
```

- Invites an accepted person to coordinate the organisation, on the caller's grant that may give the role: a coordinator of it, a steward or an administrator; the organisation must be accepted
- Someone not yet a member becomes one when they accept. A listed coordinator whose grant was revoked is restored the same way; `AlreadyCoordinator` only when they hold a live grant on every device
- Returns the invitation's hash

##### `link_accepted_coordinator`

```rust
pub fn link_accepted_coordinator(input: AcceptedInput) -> ExternResult<bool>
```

- Called by `accept_invitation` after it writes the caller's `org_coordinator` grant: writes their member link if they are not a member, and their coordinator link, both carrying the grant they gave themselves

##### `remove_organization_coordinator`

```rust
pub fn remove_organization_coordinator(input: OrganizationUserInput) -> ExternResult<bool>
```

- Removes coordinator role
- Needs a grant that may give the role (a coordinator of the organisation, a steward or an administrator), and an accepted organisation
- A coordinator cannot remove the last coordinator who holds the role (`LastCoordinator`). A steward or an administrator can, after the interface warns them; they hold every organisation ability, so they look after it until a new coordinator accepts an invitation, or suspend it
- Writes a `Removal` for the coordinator link, then revokes the user's coordinator grants for the organisation: a removal counts only on a grant that stood when it was written, and a coordinator who leaves removes themselves on their own grant. What they did as coordinator stands. Their membership stays, from the member link written while the grant stood; a member link written after the revocation counts nothing on that grant (`grant_stood_when_linked`)
- Returns success boolean

#### Query Functions

##### `get_organization_coordinators`

```rust
pub fn get_organization_coordinators(organization_original_action_hash: ActionHash) -> ExternResult<Vec<User>>
```

- Retrieves all organization coordinators
- Returns vector of user entries

##### `is_organization_coordinator`

```rust
pub fn is_organization_coordinator(input: OrganizationUserInput) -> ExternResult<bool>
```

- Verifies if user is coordinator
- Returns boolean status

##### `check_if_agent_is_organization_coordinator`

```rust
pub fn check_if_agent_is_organization_coordinator(organization_original_action_hash: ActionHash) -> ExternResult<bool>
```

- Verifies if current agent is coordinator
- Returns boolean status

##### `am_i_member_of`

```rust
pub fn am_i_member_of(organization: ActionHash) -> ExternResult<bool>
```

- Whether the caller is a member of the organisation. The administration zome asks it to leave a membership invitation out of `get_my_invitations` once its invitee is already a member.

##### `get_my_device`

```rust
pub fn get_my_device(_: ()) -> ExternResult<MyDevice>
```

- The caller's User record and the `UserAgents` link that proves this device is theirs: what an acceptance of an invitation, and a leaving, carry as proof.

##### `membership_ended_between`

```rust
pub fn membership_ended_between(input: MembershipEndedInput) -> ExternResult<bool>
```

- Whether a member's membership of an organisation was ended, by a removal or by leaving, after `since` and at or before `until`. The administration zome reads it so that an invitation written before its invitee was removed is spent with the removal: they return only by a new invitation.

### Roles and grants

A coordinator is whoever holds a live `org_coordinator` grant scoped to the organisation (see [administration](administration.md), "The chain of grants"). The `OrganizationCoordinators` link is the listing the interface reads; permission is the grant.

**The abilities** (stewarding step 1). The coordinator grant covers six abilities, each scoped to the organisation: ManageOrganisation (profile, contact person), AddMembers, RemoveMembers, PostForOrganisation and ManageListings (enforced on listings from stewarding step 3), and Dissolve, which only the organisation's own coordinators hold: it marks the coordinator role, and is the ability to close the organisation (`close_organization`; no one deletes an approved organisation). Stewards (where the stewarding module is on) and administrators hold the first five for every organisation, and ModerateListings besides, a network ability no coordinator holds: removing or restoring any listing with a reason (stewarding step 3). Giving the role is `Grant(OrgCoordinator)`.

**How the role is given.** The first coordinator is the creator, and the grant is issued by the administrator or steward who approves the organisation, on the first approval only. After that a coordinator, a steward or an administrator invites someone with `invite_coordinator_to_organization`, and they take it up themselves. The creator's powers over a proposal end at its first approval for good.

`register_approved_coordinator` is the extern the administration zome calls, in the approver's cell, to write the creator's member and coordinator links on that first approval. It needs a grant that may change a status, so it is an approver's call and not a coordinator's; it writes links only, and the grant is written by `approve_organization` before it.

**What validation enforces** (`users_organizations_integrity`):

| Op | Rule |
|---|---|
| Create `Organization` | the field rules only (a name, a valid email, a logo that is an image); the `grant` field is not read, and the app writes it empty |
| Update `Organization` | the field rules; the name of the revision it replaces, so the name never changes; and the author is the organisation's creator, or the `grant` field names a coordinator grant for this organisation or an admin grant, held by the author. Run on the entry op, the record op and the op the original's authorities receive |
| Create `OrganizationMembers` / `OrganizationCoordinators` | from an organisation to a user, by declared entry type; the tag carries a grant held by the link's author: a coordinator grant for this organisation, or a network grant that may change a status (admin, or steward with the stewarding module) |
| Create `UserUpdates` / `OrganizationUpdates` | starts at the record's original `Create`; points at an `Update` of the same type in that record's chain; written by that update's author. Readers take the newest such link as the latest revision, so nobody can point a record at an entry of their own, and nobody but a revision's own author can point it back at that revision |
| Delete `UserUpdates` / `OrganizationUpdates` | refused |
| Create `OrganizationMembers` with an invitation in its tag | written by the invitee's own device, from a membership invitation to this organisation, with a device proof (stewarding step 2) |
| Create `Removal` | of a member, coordinator or contact link of the organisation it is indexed from; on RemoveMembers for a member, `Grant(OrgCoordinator)` for a coordinator, ManageOrganisation for a contact, or, with no grant, the leaver's own device proof for their own link; a reason of at most 500 bytes; never updated |
| Create `OrganizationRemovals` | from the organisation the removed link belongs to, to a `Removal` |
| Delete `OrganizationMembers` / `OrganizationCoordinators` / `OrganizationContacts` | refused: a removal ends them |

**What it does not**, each listed in `documentation/architecture/validation.md`:

- The network-grant branch of the membership rule is there for approval, and the rule cannot tell an approval from any other moment. An administrator or a steward may write a membership link at any time; the app does so only on approval.
- A tombstone of an organisation is unchecked. Who may delete an organisation, and the last-coordinator and last-member rules, are the app's checks: validation cannot count holders.
- It cannot tell an organisation's approval from any other moment, so it accepts a coordinator grant or member link written by anyone who may give them. Readers count one written by someone else only for the organisation's creator (the approval), and one accepted from an invitation only if the invitation was open, and its inviter's grant unrevoked, when it was accepted.
- The author of any revision can link it again, and the newest link is what readers take as the latest: someone who once edited an organisation can put their old revision back on top, whether or not they still hold the role. That is the same reach as writing a fresh edit on a revoked grant, below.
- The organisation's creator passes the edit rule at any time. The app stops a creator who is no longer a coordinator; validation reads no links and cannot.
- A `User` update is not checked for its author, so the `UserUpdates` rule holds an attacker to an update they wrote themselves, and no further. The app's `update_user` refuses anyone but the author.
- Revocation is read-side, as for every grant: a removed coordinator with a modified client can still write an edit that validates. An honest client asks `can` and does not show it as theirs to make.
- An administrator can give themselves a coordinator grant for any organisation, and with it delete the organisation. Doing so leaves the grant as a record of who did it.

**Tests.** `tests/sweettest/tests/grants.rs`: `approval_makes_the_creator_coordinator_and_only_of_that_organisation`, `approval_makes_the_creator_coordinator_once`, `an_organisation_is_withdrawn_by_its_creator_before_approval_and_never_deleted_after`, `an_update_link_is_never_deleted_and_points_at_a_real_update_by_its_author`. Each names, in its doc comment, the change that turns it red. A proposal's creator reaching "Edit Organization" in the interface has no e2e case. Not covered by any test: a steward's approval, which is the only caller that reaches the status-grant branch of the membership rule (an administrator's grant already covers the coordinator branch). The update op the original's authorities receive is a unit test in `users_organizations_integrity` (`record_op_tests`).

### 6. Contact Management

#### Core Functions

##### `get_organization_contacts_links`

```rust
pub fn get_organization_contacts_links(organization_original_action_hash: ActionHash) -> ExternResult<Vec<Link>>
```

- Retrieves `OrganizationContacts` links for an organization
- Returns vector of links (at most one due to single-contact enforcement)

##### `get_organization_contact`

```rust
pub fn get_organization_contact(organization_original_action_hash: ActionHash) -> ExternResult<Option<(User, String)>>
```

- Retrieves the contact person's User entry and role string
- Returns `None` if no contact is set

##### `set_organization_contact`

```rust
pub fn set_organization_contact(input: OrganizationContactInput) -> ExternResult<bool>
```

- Sets the contact person for an organization
- Needs a ManageOrganisation grant for the organisation
- Verifies target user is a coordinator
- Ends any existing contact link with a `Removal` (single-contact enforcement)
- Creates `OrganizationContacts` link, its tag carrying the caller's grant and then the role
- Returns success boolean

##### `remove_organization_contact`

```rust
pub fn remove_organization_contact(organization_original_action_hash: ActionHash) -> ExternResult<bool>
```

- Ends the contact link with a `Removal`
- Needs a ManageOrganisation grant for the organisation
- Returns `NotContact` error if no contact exists
- Returns success boolean

##### `is_organization_contact`

```rust
pub fn is_organization_contact(input: OrganizationUserInput) -> ExternResult<bool>
```

- Checks if a specific user is the contact person
- Returns boolean status

#### Cleanup Behavior

Contact links are automatically cleaned up in:
- **`leave_organization`**: Ends the contact link with a `Removal` if the leaving member is the contact
- **`remove_organization_member`**: Ends the contact link with a `Removal` if the removed member is the contact
- **`delete_organization`**: Withdraws only a proposal, which has no contact; the contact link is never tombstoned

### 7. Status Integration

#### Query Functions

##### `is_organization_accepted`

```rust
pub fn is_organization_accepted(organization_original_action_hash: &ActionHash) -> ExternResult<bool>
```

- Checks organization status
- Verifies if status is "accepted"
- Returns boolean status
