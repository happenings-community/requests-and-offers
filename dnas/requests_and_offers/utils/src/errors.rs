use hdk::prelude::{
  wasm_error, ExternResult, HoloHashError, SerializedBytesError, ValidateCallbackResult, WasmError,
  WasmErrorInner,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CommonError {
  #[error("Memory error")]
  Memory,

  #[error("Serialization error: {0}")]
  Serialize(SerializedBytesError),

  #[error("Deserialization error")]
  Deserialize(Vec<u8>),

  #[error("HoloHash error: {0}")]
  HoloHash(HoloHashError),

  #[error("DHT error: {0}")]
  DhtError(String),

  #[error("Not a record")]
  NotRecord,

  #[error("Network error: {0}")]
  NetworkError(String),

  #[error("Timeout error: {0}")]
  TimeoutError(String),

  #[error("Entry not found: {0}")]
  EntryNotFound(String),

  #[error("Record not found: {0}")]
  RecordNotFound(String),

  #[error("Entry operation failed: {0}")]
  EntryOperationFailed(String),

  #[error("Link error: {0}")]
  LinkError(String),

  #[error("Link not found: {0}")]
  LinkNotFound(String),

  #[error("External error: {0}")]
  External(String),

  #[error("Path error: {0}")]
  PathError(String),

  #[error("Invalid data: {0}")]
  InvalidData(String),

  #[error("Action hash not found: {0}")]
  ActionHashNotFound(String),

  #[error("Cannot update archived {0}")]
  CannotUpdateArchived(String),
}

#[derive(Debug, Error)]
pub enum UsersError {
  #[error("User already exists")]
  UserAlreadyExists,

  #[error("User profile required")]
  UserProfileRequired,

  #[error("Not the author")]
  NotAuthor,

  #[error("This network has a progenitor key: its first administrator is the progenitor")]
  ProgenitorKeyConfigured,

  #[error("This network already has an administrator")]
  AdministratorAlreadyExists,
}

#[derive(Debug, Error)]
pub enum OrganizationsError {
  #[error("Organization already exists")]
  OrganizationAlreadyExists,

  #[error("Already a member")]
  AlreadyMember,

  #[error("Already a coordinator")]
  AlreadyCoordinator,

  #[error("Not a member")]
  NotMember,

  #[error("Not a coordinator")]
  NotCoordinator,

  #[error("Only its creator withdraws an organisation, and only before it is approved")]
  NotWithdrawable,

  #[error("Cannot remove last member")]
  LastMember,

  #[error("Cannot remove last coordinator")]
  LastCoordinator,

  #[error("Already a contact")]
  AlreadyContact,

  #[error("Not a contact")]
  NotContact,

  #[error("an accepted coordinator role carries its grant")]
  CoordinatorRoleWithoutGrant,

  #[error("This organisation is suspended or closed: its listings can only be removed until it is accepted again")]
  ListingsPaused,
}

#[derive(Debug, Error)]
pub enum AdministrationError {
  #[error("Already an admin")]
  AlreadyAdmin,

  #[error("Cannot remove last admin")]
  LastAdmin,

  #[error("Entity not accepted: {0}")]
  EntityNotAccepted(String),

  #[error("Unauthorized")]
  Unauthorized,

  /// The same text as [`GrantValidationError::UnknownRole`]: this one is the app's,
  /// before anything is written; that one is validation's.
  #[error("Unknown role: {0}")]
  UnknownRole(String),

  #[error("That invitation is no longer open")]
  InvitationNotOpen,

  #[error("You have already taken up that invitation: returning needs a new one")]
  InvitationTakenUp,

  #[error("a coordinator role names its organisation")]
  CoordinatorRoleNeedsOrganisation,

  #[error("An administrator accepts the role from an invitation: invite them instead")]
  AdminComesByInvitation,

  #[error("That invitation was written before you were removed: returning needs a new one")]
  InvitationPredatesRemoval,

  #[error("An invitation from this grant would be too many invitations from the start of the network to count: invite from a grant nearer to it")]
  InvitationTooDeep,

  #[error("An administrator leaves only by remove_administrator")]
  AdminLeavesByRemoval,
}

#[derive(Debug, Error)]
pub enum StatusError {
  #[error("Already a status")]
  AlreadyStatus,

  #[error("Invalid status change")]
  InvalidStatusChange,

  #[error("This organisation is already closed")]
  AlreadyClosed,
  #[error("This would leave the network with no administrator")]
  LeavesNoAdministrator,
  #[error("Only another administrator or steward can accept your profile, or give it a temporary suspension")]
  OwnProfileRaised,
  #[error("This organisation is not approved yet, so there is nothing to close: withdraw the proposal instead")]
  CloseNotApproved,
  #[error("This organisation is suspended, so it cannot be closed until the suspension is lifted")]
  CloseWhileSuspended,

  #[error("Duration in days not provided")]
  DurationInDaysNotProvided,

  #[error("A temporary suspension lasts a whole number of days, at least one: {0}")]
  DurationInDaysOutOfRange(i64),
}

#[derive(Debug, Error)]
pub enum ServiceTypeError {
  #[error("Service type is already approved")]
  AlreadyApproved,
}

/// Errors the service types and mediums of exchange coordinators return for the
/// links between the catalogue and the listings that name it.
#[derive(Debug, Error)]
pub enum CatalogueError {
  #[error("A listing's service type and mediums of exchange never change, so their links are never removed: remove or archive the listing instead")]
  ListingLinksStay,
}

impl From<CatalogueError> for WasmError {
  fn from(err: CatalogueError) -> Self {
    wasm_error!(WasmErrorInner::Guest(err.to_string()))
  }
}

/// Errors the exchanges coordinator returns to a caller, for the terms a proposal was
/// made against (#687 review, points 3 and 4). The texts are what a member sees.
#[derive(Debug, Error)]
pub enum ExchangeError {
  #[error("This medium of exchange has been renamed since the page loaded: reload and propose again")]
  MediumRenamed,
  #[error("The offer you named as the return has changed since the page loaded: reload and propose again")]
  ReturnOfferChanged,
  #[error("The listing has changed since this proposal was made: both of you need to agree its new terms, so propose again")]
  ListingRevised,
  #[error("The offer named as the return has changed since this proposal was made: propose again on its new terms")]
  ReturnOfferRevised,
  #[error("This listing's service type has been retired, so it takes no new proposals")]
  ServiceTypeRetired,
  #[error("This medium of exchange has been retired: choose another the listing names")]
  MediumRetired,
}

impl From<ExchangeError> for WasmError {
  fn from(err: ExchangeError) -> Self {
    wasm_error!(WasmErrorInner::Guest(err.to_string()))
  }
}

/// Errors the messaging coordinator returns to a caller. The texts are what a member
/// sees, and the Sweettests match on parts of them, so change a text only on purpose.
#[derive(Debug, Error)]
pub enum MessagingError {
  #[error("Message content is {bytes} bytes, over the {limit} byte limit")]
  ContentTooLong { bytes: usize, limit: usize },

  #[error("That member is not accepted yet, and only a network administrator can write to them")]
  RecipientNotAccepted,

  #[error("Could not encode message: {0}")]
  Encode(String),

  #[error("You need a member profile before you can send messages")]
  SenderHasNoProfile,

  #[error("Your member profile is not accepted yet, so you cannot send messages")]
  SenderNotAccepted,

  #[error("Case ID is {bytes} bytes, over the {limit} byte limit")]
  CaseIdTooLong { bytes: usize, limit: usize },

  #[error("A permission name is {bytes} bytes, over the {limit} byte limit")]
  PermissionNameTooLong { bytes: usize, limit: usize },

  /// The argument names the role: "admin", a permission's name, or "organisation coordinator".
  #[error(
    "The {0} role is not enabled yet. Alpha 2 switches on the admin role first; stewards and named permissions arrive with the roles brief, and organisation coordinators with the organisations brief."
  )]
  RoleNotEnabled(String),

  /// The argument completes the sentence: "Only a holder of that role can {0}".
  #[error("Only a holder of that role can {0}")]
  HolderOnly(String),

  #[error("That role has no holders, so there is nowhere to deliver to")]
  RoleHasNoHolders,

  #[error("Your membership has no member grant yet, so you cannot send messages")]
  NoMemberGrantYet,

  #[error(
    "A message carries either text or a listing, never both. Send the listing as its own card."
  )]
  TextAndListing,

  #[error("A message carries text or a listing. This one has neither.")]
  EmptyMessage,

  #[error("Send ID is {bytes} bytes, over the {limit} byte limit")]
  SendIdTooLong { bytes: usize, limit: usize },

  #[error("A send needs a send ID, so that one with no answer can be checked before it is tried again")]
  SendIdMissing,

  /// Carries `messaging::message::DEVICES_NOT_FOUND`, which the coordinator keeps beside
  /// the reasoning for its wording.
  #[error("{0}")]
  DevicesNotFound(String),
}

impl From<CommonError> for WasmError {
  fn from(err: CommonError) -> Self {
    match err {
      CommonError::Memory => wasm_error!(WasmErrorInner::Memory),
      CommonError::Serialize(e) => wasm_error!(WasmErrorInner::Serialize(e)),
      CommonError::Deserialize(e) => wasm_error!(WasmErrorInner::Deserialize(e)),
      CommonError::HoloHash(e) => wasm_error!(WasmErrorInner::Guest(e.to_string())),
      CommonError::DhtError(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
      CommonError::RecordNotFound(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
      err @ CommonError::NotRecord => wasm_error!(WasmErrorInner::Guest(err.to_string())),
      CommonError::NetworkError(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
      CommonError::TimeoutError(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
      CommonError::EntryNotFound(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
      CommonError::EntryOperationFailed(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
      CommonError::LinkError(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
      CommonError::LinkNotFound(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
      CommonError::External(msg) => wasm_error!(WasmErrorInner::Host(msg)),
      CommonError::PathError(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
      CommonError::InvalidData(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
      CommonError::ActionHashNotFound(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
      CommonError::CannotUpdateArchived(msg) => wasm_error!(WasmErrorInner::Guest(msg)),
    }
  }
}

impl From<UsersError> for WasmError {
  fn from(err: UsersError) -> Self {
    wasm_error!(WasmErrorInner::Guest(err.to_string()))
  }
}

impl From<ServiceTypeError> for WasmError {
  fn from(err: ServiceTypeError) -> Self {
    wasm_error!(WasmErrorInner::Guest(err.to_string()))
  }
}

impl From<OrganizationsError> for WasmError {
  fn from(err: OrganizationsError) -> Self {
    wasm_error!(WasmErrorInner::Guest(err.to_string()))
  }
}

impl From<AdministrationError> for WasmError {
  fn from(err: AdministrationError) -> Self {
    wasm_error!(WasmErrorInner::Guest(err.to_string()))
  }
}

impl From<StatusError> for WasmError {
  fn from(err: StatusError) -> Self {
    wasm_error!(WasmErrorInner::Guest(err.to_string()))
  }
}

impl From<MessagingError> for WasmError {
  fn from(err: MessagingError) -> Self {
    wasm_error!(WasmErrorInner::Guest(err.to_string()))
  }
}

// ---------------------------------------------------------------------------
// Validation reasons. A validation callback refuses an op with
// `ValidateCallbackResult::Invalid(reason)`, and every reason comes from one
// of the enums below through `invalid`, never a string built at the call
// site. The text of each variant is what peers, tests and the UI read, so a
// change to it is a change to the network's verdicts.
// ---------------------------------------------------------------------------

/// A reason a validation callback may give: one of the enums below, and nothing else.
/// The trait is sealed, so a string cannot be passed to `invalid` or `verdict`. That is
/// as far as the compiler goes: `ValidateCallbackResult::Invalid(..)` written by hand
/// still compiles, and review holds the rest of the rule above.
pub trait ValidationReason: std::fmt::Display + sealed::Sealed {}

mod sealed {
  pub trait Sealed {}
}

macro_rules! validation_reasons {
  ($($reason:ident),* $(,)?) => {
    $(
      impl sealed::Sealed for $reason {}
      impl ValidationReason for $reason {}
    )*
  };
}

/// What one link rule found wrong with a link (#234): an end, the tag, the writer
/// or a tombstone. Not a reason on its own: [`LinkValidationError::Refused`] names
/// the link type before it.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum LinkProblem {
  #[error("the link's {0} must be an agent key")]
  NotAnAgent(String),

  #[error("the link's {0} must be one of its named paths")]
  NotANamedPath(String),

  #[error("the link's {which} must be one of: {paths}")]
  NotOneOfPaths { which: String, paths: String },

  #[error("the link's {0} must be a record")]
  NotARecord(String),

  #[error("the link's {0} must be a create or an update")]
  NotACreateOrUpdate(String),

  #[error("the link's {0} must be an original record, not a revision")]
  NotAnOriginal(String),

  #[error("the link's {which} must be a {kinds}")]
  WrongKind { which: String, kinds: String },

  #[error("this link's tag must be empty")]
  TagNotEmpty,

  #[error("only the author of the link's {0} may write this link")]
  NotAuthorOfEnd(String),

  #[error("the link's {0} must be its author's own key")]
  NotOwnKey(String),

  #[error("the link's {0} is a path, which has no author")]
  PathHasNoAuthor(String),

  #[error("this link is never tombstoned")]
  NeverTombstoned,

  #[error("only the link's author may tombstone it")]
  OnlyAuthorTombstones,

  #[error("a status link's tag names the decision: approved, rejected or retired")]
  NotADecisionTag,

  #[error("the status could not be read")]
  StatusUnreadable,

  #[error("the link's tag must name the status entry's decision")]
  TagNotStatusDecision,

  #[error("a status is linked only from the {0} it decides")]
  StatusFromAnotherItem(String),

  #[error("the contact role must be 1 to {0} bytes of text")]
  ContactRoleLength(usize),

  #[error("the contact role must be text")]
  ContactRoleNotText,

  #[error("an active listing is linked from the bucket of the week it was created in, week {0}")]
  NotItsWeek(i64),

  #[error("a week link's tag must name a week")]
  WeekTagNotAWeek,

  #[error("a week link names the week it is written in or the one before, not week {0}")]
  WeekNotOfItsTime(i64),

  #[error("a week link's target must be week {0}'s bucket")]
  WeekTargetNotItsBucket(i64),

  /// The grant named in the tag does not carry the act: the chain of grants' own reason.
  #[error("{0}")]
  Grant(GrantValidationError),
}

/// A link the link rules refuse (#234).
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum LinkValidationError {
  #[error("{link}: {problem}")]
  Refused { link: String, problem: LinkProblem },

  #[error("{0}: nothing writes this link type")]
  NothingWrites(String),
}

/// The record rules the link rules bring for shared things and listings (#234):
/// a catalogue decision is a status entry, and nothing shared is tombstoned.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RecordRuleValidationError {
  #[error("a status entry records a decision, so it is never Pending")]
  StatusIsPending,

  #[error("a status names the original record of a {0}")]
  StatusNotOfAnOriginal(String),

  #[error("deciding a {item}'s status is a role act: {reason}")]
  DecisionIsRoleAct { item: String, reason: GrantValidationError },

  #[error("only a {0}'s creator tombstones it")]
  OnlyCreatorTombstones(String),

  #[error("a {0} is never tombstoned; a role holder retires it through its status")]
  NeverTombstoned(String),

  #[error("A status entry is never edited; a later decision is a new status entry")]
  StatusEdited,

  #[error("A {item} and its statuses are never tombstoned; a role holder retires it through its status ({op})")]
  CatalogueTombstoned { item: String, op: String },
}

/// What is wrong with the approval a listing names for a catalogue item
/// (`utils::listings::check_approval`). Not a reason on its own:
/// [`ListingValidationError::Approval`] names the listing before it.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ApprovalProblem {
  #[error("must name the approval of its {0}")]
  Missing(String),

  #[error("names as its {0} approval a record that is not a decision on a {0}")]
  NotADecision(String),

  #[error("names a {0} decision that could not be read")]
  Unreadable(String),

  #[error("names the approval of another {0}")]
  OfAnotherItem(String),

  #[error("names a decision that {decided} its {item}, not an approval")]
  NotAnApproval { decided: String, item: String },
}

/// What an update changes that the revision before it fixed
/// (`utils::listings::check_unchanged`, `check_same_approval`). Not a reason on
/// its own: [`ListingValidationError::Revision`] names the listing before it.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RevisionProblem {
  #[error("service type cannot change; publish a new listing for a different one")]
  ServiceTypeChanged,

  #[error("previous revision names no service type")]
  NoServiceTypeBefore,

  #[error("previous revision names no service type approval")]
  NoApprovalBefore,

  #[error("service type approval cannot change on an update")]
  ApprovalChanged,

  #[error("mediums of exchange cannot change; publish a new listing for different ones")]
  MediumsChanged,

  #[error("medium of exchange approvals cannot change on an update")]
  MediumApprovalsChanged,
}

/// What is wrong with the list of mediums of exchange a listing names
/// (`utils::listings::check_medium_list`). Not a reason on its own:
/// [`ListingValidationError::Mediums`] names the listing before it.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MediumsProblem {
  #[error("names at least one medium of exchange")]
  NoneNamed,

  #[error("names at most {0} mediums of exchange")]
  TooMany(usize),

  #[error("must name one approval for each medium of exchange, in the same order")]
  ApprovalsDoNotMatch,

  #[error("names each medium of exchange once")]
  Repeated,
}

validation_reasons!(
  CommonValidationError,
  UserValidationError,
  OrganizationValidationError,
  StatusValidationError,
  ServiceTypeValidationError,
  MediumOfExchangeValidationError,
  RequestValidationError,
  OfferValidationError,
  ExchangeValidationError,
  GrantValidationError,
  InvitationValidationError,
  MessagingValidationError,
  TimeframeValidationError,
  ListingValidationError,
  LinkValidationError,
  RecordRuleValidationError,
);

/// Refuses an op with `reason` as the verdict's text.
pub fn invalid(reason: impl ValidationReason) -> ExternResult<ValidateCallbackResult> {
  Ok(verdict(reason))
}

/// The same refusal as a bare verdict, for a rule written as a pure function that
/// returns `ValidateCallbackResult` rather than `ExternResult` (messaging's, which
/// its unit tests call directly). `invalid` is this, wrapped.
pub fn verdict(reason: impl ValidationReason) -> ValidateCallbackResult {
  ValidateCallbackResult::Invalid(reason.to_string())
}

/// The reasons every zome's delete routing shares.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CommonValidationError {
  #[error("Original action for a delete must be a Create or Update action")]
  DeleteOfNonCreation,

  #[error("Original record for a delete of a public entry must contain an entry")]
  DeletedPublicEntryMissing,

  #[error("Original app entry must be one of the defined entry types for this zome")]
  UnknownAppEntry,

  #[error("Original record for a delete must contain an entry")]
  DeletedEntryMissing,

  #[error("{name} link starts at the original record of {kind}")]
  UpdatesLinkBase { name: String, kind: String },

  #[error("{name} link points at an update of {kind}")]
  UpdatesLinkTarget { name: String, kind: String },

  #[error("{0} link points at an update of the record it starts at")]
  UpdatesLinkOtherRecord(String),

  #[error("{0} link is written by the author of the update it points at")]
  UpdatesLinkAuthor(String),
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum UserValidationError {
  #[error("User name cannot be empty")]
  NameEmpty,

  /// The two allowed user types, in the order the message names them.
  #[error("User Type must be '{0}' or '{1}'.")]
  InvalidUserType(String, String),

  #[error("User picture must be a valid image")]
  PictureInvalid,

  #[error("Email is not valid")]
  EmailInvalid,

  #[error("User profile cannot be deleted")]
  DeleteRefused,

  #[error("UserUpdates links cannot be deleted")]
  UpdatesLinkDeleteRefused,

  #[error("only a User's author may link agents to it")]
  AgentsLinkFromForeignUser,

  #[error("a UserAgents link must point to its author's own key")]
  AgentsLinkToForeignKey,

  #[error("a MyUser link must start at its author's own key")]
  MyUserLinkFromForeignKey,

  #[error("a MyUser link must point to a User its author wrote")]
  MyUserLinkToForeignUser,

  #[error("a User is updated only by its author")]
  UpdateNotByAuthor,

  #[error("UserAgents and MyUser links are never deleted")]
  IdentityLinkDeleteRefused,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OrganizationValidationError {
  #[error("An organisation needs a name")]
  NameEmpty,

  #[error("An organisation's name never changes")]
  NameChanged,

  #[error("Organization logo must be a valid image")]
  LogoInvalid,

  #[error("Email is not valid")]
  EmailInvalid,

  #[error("OrganizationUpdates links cannot be deleted")]
  UpdatesLinkDeleteRefused,

  #[error("editing an organisation is a role act: {0}")]
  EditIsRoleAct(String),

  #[error("a link to an organisation's {0} starts at the organisation")]
  MembershipLinkBase(String),

  #[error("a link to an organisation's {0} points at a user")]
  MembershipLinkTarget(String),

  #[error("changing an organisation's {what} is a role act: {reason}")]
  MembershipIsRoleAct { what: String, reason: String },

  #[error("naming an organisation's contact person is a role act: {0}")]
  ContactIsRoleAct(String),

  #[error("a removal names an organisation's member, coordinator or contact link")]
  RemovalNotOfMembership,

  #[error("removing someone from an organisation is a role act: {0}")]
  RemovalIsRoleAct(String),

  #[error("leaving names your own link and proves the device is yours")]
  LeavingNotYourOwn,

  #[error("a removal's reason is at most {0} bytes")]
  RemovalReasonTooLong(usize),

  #[error("a removal is a record: never updated or deleted")]
  RemovalIsARecord,

  #[error("an organisation is deleted only by its creator")]
  DeleteNotByCreator,

  #[error("an organisation's member, coordinator and contact links are never tombstoned; write a removal")]
  MembershipTombstoneRefused,

  #[error("an OrganizationRemovals link runs from the organisation to a removal of one of its links, written by the remover")]
  RemovalLinkMismatch,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum StatusValidationError {
  #[error("Invalid status type: {0}")]
  InvalidStatusType(String),

  #[error("Suspended status must have a reason")]
  SuspendedWithoutReason,

  #[error("Temporarily suspended status must have a timestamp")]
  TemporarySuspensionWithoutTimestamp,

  #[error("Indefinitely suspended status must not have a timestamp")]
  IndefiniteSuspensionWithTimestamp,

  #[error("a temporary suspension must end after the moment it is written")]
  SuspensionEndsBeforeWritten,

  #[error("Status cannot be deleted")]
  DeleteRefused,

  #[error("StatusUpdates links cannot be deleted")]
  UpdatesLinkDeleteRefused,

  #[error("a status change is a role act: {0}")]
  ChangeIsRoleAct(String),

  #[error("a status names the record it belongs to")]
  EntityMissing,

  #[error("a status keeps the record it belongs to")]
  EntityChanged,

  #[error("an entity's first status is written by the entity's author")]
  PendingForAnothersEntity,

  #[error("An EntityStatus link points at a status record")]
  EntityStatusLinkTarget,

  #[error("An EntityStatus link is written by the author of the status it points at")]
  EntityStatusLinkAuthor,

  #[error("the accepted index is written with an admin or steward grant: {0}")]
  AcceptedIndexWithoutGrant(String),

  #[error("An EntityStatus link points at a status's first record, not a revision")]
  EntityStatusLinkNotRoot,

  #[error("An EntityStatus link starts at the record its status names")]
  EntityStatusLinkOtherEntity,

  #[error("An AllStatuses link points at a status's first record")]
  AllStatusesLinkTarget,

  #[error("An AcceptedEntity link points at an entity's original record")]
  AcceptedIndexTarget,

  #[error("{0} links are never tombstoned: readers decide from the status records")]
  IndexTombstoneRefused(String),

  #[error("A profile is accepted, or given a temporary suspension, only by someone else; the one exception is the network's first administrator, on the root grant")]
  OwnProfileRaised,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ServiceTypeValidationError {
  #[error("ServiceType name cannot be empty")]
  NameEmpty,

  #[error("ServiceType description cannot be empty")]
  DescriptionEmpty,

  #[error("Changing a service type is a role act: {0}")]
  ChangeIsRoleAct(String),

  #[error("Creating a service type is a role act: {0}")]
  CreateIsRoleAct(String),
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MediumOfExchangeValidationError {
  #[error("MediumOfExchange code cannot be empty")]
  CodeEmpty,

  #[error("MediumOfExchange name cannot be empty")]
  NameEmpty,

  #[error("MediumOfExchange exchange_type must be either 'base' or 'currency'")]
  InvalidExchangeType,

  #[error("Changing a medium of exchange is a role act: {0}")]
  ChangeIsRoleAct(String),

  #[error("Creating a medium of exchange is a role act: {0}")]
  CreateIsRoleAct(String),

  #[error("a medium of exchange keeps its code and exchange type; its name and description may change")]
  KindChanged,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RequestValidationError {
  #[error("Request title cannot be empty")]
  TitleEmpty,

  #[error("Request description cannot be empty")]
  DescriptionEmpty,

  #[error("Request description cannot exceed 1000 characters")]
  DescriptionTooLong,

  #[error("an update of a request replaces a request")]
  UpdateOfNonRequest,

  #[error("Posting a request is a role act: {0}")]
  PostIsRoleAct(String),

  #[error("Changing a request is a role act: {0}")]
  ChangeIsRoleAct(String),
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OfferValidationError {
  #[error("Offer title cannot be empty")]
  TitleEmpty,

  #[error("Offer description cannot be empty")]
  DescriptionEmpty,

  #[error("Offer description cannot exceed 1000 characters")]
  DescriptionTooLong,

  #[error("an update of an offer replaces an offer")]
  UpdateOfNonOffer,

  #[error("Posting an offer is a role act: {0}")]
  PostIsRoleAct(String),

  #[error("Changing an offer is a role act: {0}")]
  ChangeIsRoleAct(String),
}

/// The exchange rules. A `String` field names the record or the side the
/// rule is about ("listing", "agreement", "primary", ...).
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ExchangeValidationError {
  #[error("an agreement's listing side is its poster or holds ManageListings for the listing's organisation")]
  ListingSideCannotStand,

  #[error("{0} must be referenced by its Create")]
  NotACreate(String),

  #[error("{0} has no entry")]
  NoEntry(String),

  #[error("{0} term of kind gift or tbd carries no quantity")]
  TermGiftWithQuantity(String),

  #[error("{0} term of kind gift or tbd conforms to nothing")]
  TermGiftConforms(String),

  #[error("{0} term names no resource specification")]
  TermWithoutSpecification(String),

  #[error("{side} term quantity is not a decimal: {problem}")]
  TermQuantityNotDecimal { side: String, problem: String },

  #[error("{0} term quantity must be positive with a unit")]
  TermQuantityInvalid(String),

  #[error("an interest names its own author's user")]
  InterestForeignUser,

  #[error("agreement and its interest name different listings")]
  AgreementListingMismatch,

  #[error("agreement and its interest disagree on listing type")]
  AgreementListingTypeMismatch,

  #[error("a member cannot exchange with themselves")]
  SelfExchange,

  #[error("agreement author is neither the listing author nor the interested member")]
  AgreementAuthorNotParty,

  #[error("counterparty is not the other party")]
  CounterpartyNotOtherParty,

  #[error("provider and receiver do not match the listing type and its parties")]
  PartiesMismatch,

  #[error("primary term is the service provided")]
  PrimaryNotService,

  #[error("reciprocal term is what the provider receives")]
  ReciprocalNotReceived,

  #[error("agreement names no medium of exchange")]
  NoMedium,

  #[error("agreement's medium of exchange must be an original medium of exchange")]
  MediumNotAMedium,

  #[error("agreement's medium of exchange must be one its listing names")]
  MediumNotOnListing,

  #[error("an agreement's medium revision is a revision of its medium of exchange")]
  MediumRevisionOfOtherMedium,

  #[error("an agreement's medium label is the name of the medium revision it names")]
  MediumLabelMismatch,

  #[error("a service return's offer revision is a revision of its offer")]
  ReturnOfferRevisionOfOtherOffer,

  #[error("an agreement's listing revision is a revision of its listing")]
  ListingRevisionOfOtherListing,

  #[error("a new agreement's return is a service, a currency or a gift, not to be decided")]
  ReciprocalToBeDecided,

  #[error("a currency return needs a currency medium of exchange")]
  CurrencyWithoutCurrencyMedium,

  #[error("a currency return is in the agreement's medium of exchange")]
  CurrencyNotInMedium,

  #[error("a service return needs the Service Exchange medium")]
  ServiceWithoutServiceExchange,

  #[error("a gift needs a base medium other than Service Exchange")]
  GiftUnderWrongMedium,

  #[error("a service return names the offer of the member who gives it")]
  ReturnOfferMissing,

  #[error("only a service return names an offer")]
  ReturnOfferUnexpected,

  #[error("a service return's offer must be an original offer")]
  ReturnOfferNotAnOffer,

  #[error("a service return's offer is written by the member who gives the return")]
  ReturnOfferNotGivers,

  #[error("a service return names its offer's title")]
  ReturnOfferTitleMismatch,

  #[error("only the member a proposal was sent to may counter it")]
  CounterByNonRecipient,

  #[error("a counter is written immediately after its decline")]
  CounterNotAfterDecline,

  #[error("a counter's decline must be of the proposal it counters")]
  CounterDeclineOfOtherProposal,

  #[error("a counter's decline must decline the proposal")]
  CounterDeclineAccepts,

  #[error("a counter's decline must be written by the counter's author")]
  CounterDeclineByOther,

  #[error("a counter keeps the listing, the interest and the parties of the proposal it answers")]
  CounterChangesParties,

  #[error("a counter keeps the medium of exchange and the terms text")]
  CounterChangesMediumOrTerms,

  #[error("a counter keeps both services; only the quantities may change")]
  CounterChangesServices,

  #[error("a counter keeps each quantity's unit; only the amount may change")]
  CounterChangesUnit,

  #[error("a counter changes a quantity or the timeframe")]
  CounterChangesNothing,

  #[error("only the counterparty responds to an agreement")]
  ResponseByNonCounterparty,

  #[error("a member does not answer a proposal about their own interest, even standing for the listing")]
  ResponseToOwnProposal,

  #[error("this member has already responded to this proposal")]
  AlreadyResponded,

  #[error("only a party to the agreement writes a {0}")]
  PartyEntryByNonParty(String),

  #[error("rating is 0 to 5")]
  RatingOutOfRange,

  #[error("exchange records are append-only; nothing is updated")]
  UpdateRefused,

  #[error("only the interested member withdraws their interest")]
  InterestWithdrawnByOther,

  #[error("exchange records are append-only; only an interest is withdrawn")]
  DeleteRefused,

  #[error("exchange links are never deleted")]
  LinkDeleteRefused,

  #[error("{0} link base is not an action hash")]
  LinkBaseNotActionHash(String),

  #[error("{0} link target is not an action hash")]
  LinkTargetNotActionHash(String),

  #[error("counter link ends are not action hashes")]
  CounterLinkEndsNotActionHashes,

  #[error("only the counter's author links a proposal to its counter")]
  CounterLinkByOther,

  #[error("a counter link points at the counter-proposal that answers its base")]
  CounterLinkWrongTarget,

  #[error("an interest is a role act: {0}")]
  InterestIsRoleAct(String),

  #[error("this member already has an interest in this listing")]
  InterestAlreadyLive,

  #[error("an agreement is a role act: {0}")]
  AgreementIsRoleAct(String),
}

/// The reasons the chain of grants gives, from the shared checks in `grants.rs`
/// and from the administration zome's own validation of grants, revocations and
/// their index links.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum GrantValidationError {
  #[error("Unknown role: {0}")]
  UnknownRole(String),

  #[error("the root grant is not signed by the progenitor key")]
  RootNotSignedByProgenitor,

  #[error("the root grant is written by the progenitor")]
  RootNotWrittenByProgenitor,

  #[error("the grant named is not a role grant")]
  NotARoleGrant,

  #[error("the grant named has no entry")]
  GrantHasNoEntry,

  #[error("the grant named does not read as one: {0}")]
  GrantUnreadable(String),

  /// The ability as its `Debug` form, as the reason has always read.
  #[error("this write needs a grant for {0}")]
  NeedsGrant(String),

  #[error("the grant carried is held by someone else")]
  HeldBySomeoneElse,

  #[error("a {role} grant does not cover {ability} here")]
  DoesNotCover { role: String, ability: String },

  #[error("an entity's chain holds creates and updates only")]
  ChainNotCreatesAndUpdates,

  #[error("the link's tag does not carry a grant")]
  TagCarriesNoGrant,

  #[error("a {0} grant needs the stewarding module, and this network does not have it")]
  NeedsStewarding(String),

  #[error("a {0} grant does not take a scope")]
  ScopeNotTaken(String),

  #[error("a {0} grant needs a scope")]
  ScopeNeeded(String),

  #[error("the progenitor key grants the first administrators, nothing else")]
  ProgenitorGrantsAdminsOnly,

  #[error("a grant is written by the holder of the grant it rests on")]
  NotHolderOfParent,

  #[error("a {granter} may not grant {role} here")]
  MayNotGrant { granter: String, role: String },

  #[error("a revocation is written by the holder of the grant it rests on")]
  RevocationNotByHolder,

  #[error("a {authority} may not revoke a {role} grant here")]
  MayNotRevoke { authority: String, role: String },

  #[error("an index link is written by the agent who wrote the grant")]
  IndexLinkNotByGranter,

  #[error("this index holds {index} grants, and the tag carries a {carried} grant")]
  IndexHoldsOtherRole { index: String, carried: String },

  #[error("a grant index link points at the grant its tag carries")]
  IndexLinkTargetMismatch,

  #[error("an agent's grant index holds that agent's grants")]
  AgentIndexHoldsOthers,

  #[error("a {0} index link starts at the grant's holder")]
  HolderLinkBaseMismatch(String),

  #[error("a revocation link points at a revocation record")]
  RevocationLinkTarget,

  #[error("a revocation link is written by the revoker")]
  RevocationLinkNotByRevoker,

  #[error("a revocation link starts at the grant it revokes")]
  RevocationLinkBase,

  #[error("a grant or a revocation is never updated")]
  UpdateRefused,

  #[error("A grant or a revocation is a record and cannot be deleted; revoke a grant instead")]
  DeleteRefused,

  #[error("a grant index is a record and is never tombstoned")]
  IndexTombstoneRefused,

  #[error("an administrator roster link is never tombstoned: removing an administrator revokes their grant, and the roster lists only those whose grant stands")]
  RosterTombstoneRefused,
}

/// The reasons an invitation, or a grant or membership accepted from one, is refused
/// (stewarding step 2, ruling 46).
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum InvitationValidationError {
  #[error("an invitation is written by the holder of the grant it rests on")]
  NotByGrantHolder,

  #[error("member grants come with acceptance, not by invitation")]
  MemberRoleNotInvited,

  #[error("inviting someone to an organisation needs a grant that may add its members: {0}")]
  MembershipNeedsAddMembers(String),

  #[error("an invitation is never updated")]
  UpdateRefused,

  #[error("an invitation is withdrawn only by its inviter")]
  WithdrawnOnlyByInviter,

  #[error("the invitation named is not an invitation")]
  NotAnInvitation,

  #[error("the invitation named does not read as one: {0}")]
  Unreadable(String),

  #[error("a grant accepted from an invitation is written by its holder")]
  AcceptedNotByHolder,

  #[error("the invitation offers something else")]
  OffersSomethingElse,

  #[error("the device proof is not a link from the invited person to a device")]
  DeviceProofNotUserAgents,

  #[error("the device accepting is not the invited person's")]
  DeviceNotInvitees,

  #[error("this device has already accepted this invitation")]
  UsedBefore,

  #[error("the link's tag does not carry an invitation and a device proof")]
  TagCarriesNoInvitation,

  #[error("an administrator or steward accepts the role from an invitation")]
  NetworkRoleNeedsConsent,

  #[error("an invitations link runs from the invited person to an invitation its inviter wrote")]
  IndexLinkMismatch,

  #[error("an invitations link is never tombstoned; withdraw the invitation")]
  IndexTombstoneRefused,
}

/// The reasons the messaging integrity zome gives.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MessagingValidationError {
  #[error("Messaging entries cannot be updated")]
  UpdateRefused,

  #[error("Encrypted message is {len} bytes, over the {limit} byte limit")]
  CiphertextTooLong { len: usize, limit: usize },

  #[error("Only the author of an entry may delete it")]
  DeleteByNonAuthor,

  #[error("An Inbox link must be authored by the author of the message it points to")]
  InboxLinkAuthor,

  #[error("Only the author of an Inbox link may delete it")]
  InboxLinkDeleteByNonAuthor,

  #[error("An Inbox link's tag must be empty, and this one is {0} bytes")]
  InboxLinkTagNotEmpty(usize),

  #[error("Sending a message is a member act: {0}")]
  SendIsMemberAct(String),

  #[error("An Inbox link's base must be an agent key")]
  InboxLinkBase,

  #[error("An Inbox link's target must be an action hash")]
  InboxLinkTargetNotAction,

  #[error("An Inbox link's target must be an app entry")]
  InboxLinkTargetNotAppEntry,

  #[error("An Inbox link's target record must contain its entry")]
  InboxLinkTargetMissingEntry,

  #[error("An Inbox link's target must be an EncryptedMessage")]
  InboxLinkTargetNotMessage,
}

/// A timeframe on a listing or an agreement (#380). Shared by the requests,
/// offers and exchanges zomes, so the three say the same thing.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TimeframeValidationError {
  #[error("a timeframe must end after the moment it is written")]
  EndsBeforeWritten,

  #[error("a timeframe must end within {0} days of being written")]
  EndsTooLate(u64),

  #[error("a timeframe must not start after it ends")]
  StartsAfterEnd,
}

/// A listing's figures (#380): its time estimate and its amount. The estimate
/// describes the task and is never exchanged; the amount is what the listing
/// asks or offers in payment, in a unit.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ListingValidationError {
  #[error("a time estimate is not a decimal: {0}")]
  TimeEstimateNotDecimal(String),

  #[error("an amount is not a decimal: {0}")]
  AmountNotDecimal(String),

  #[error("an amount must be above zero")]
  AmountNotPositive,

  #[error("an amount must name its unit")]
  AmountWithoutUnit,

  #[error("{0} must name its service type")]
  NamesNoServiceType(String),

  #[error("{0}'s service type must be the original record of a service type")]
  ServiceTypeNotAnOriginal(String),

  #[error("The {0} this updates could not be read")]
  PreviousUnreadable(String),

  /// The approval a listing names for a catalogue item it uses (#257).
  #[error("{listing} {problem}")]
  Approval { listing: String, problem: ApprovalProblem },

  /// What an update changes that the previous revision fixed (#257).
  #[error("{listing}'s {problem}")]
  Revision { listing: String, problem: RevisionProblem },

  #[error("A listing's service type link must name the {0} by action hash")]
  LinkEndNotAnAction(String),

  #[error("A listing's service type link must join a listing of that kind")]
  LinkJoinsAnotherKind,

  #[error("The listing this link names could not be read")]
  LinkedListingUnreadable,

  #[error("A listing may be linked only to the service type its entry names")]
  LinkedToAnotherServiceType,

  #[error("A listing that names no service type cannot be linked to one")]
  LinkedButNamesNone,

  /// The shape of a listing's mediums of exchange (#234).
  #[error("{listing} {problem}")]
  Mediums { listing: String, problem: MediumsProblem },

  #[error("{0}'s medium of exchange must be the original record of a medium of exchange")]
  MediumNotAnOriginal(String),

  #[error("A listing's medium of exchange link must name the {0} by action hash")]
  MediumLinkEndNotAnAction(String),

  #[error("A listing's medium of exchange link must join a listing of that kind")]
  MediumLinkJoinsAnotherKind,

  #[error("A listing may be linked only to a medium of exchange its entry names")]
  LinkedToAnotherMedium,

  // Who may post, change, remove and restore a listing (stewarding step 3).
  #[error("{0}'s organisation grant needs an organisation")]
  OrganisationGrantWithoutOrganisation(String),

  #[error("{0}'s organisation must be the original record of an organisation")]
  OrganisationNotAnOriginal(String),

  #[error("Posting {what} for an organisation is a role act: {reason}")]
  PostForOrganisationIsRoleAct { what: String, reason: String },

  #[error("{0}'s organisation is set when it is posted and never changes")]
  OrganisationChanged(String),

  #[error("Changing {what} is a role act: {reason}")]
  ChangeIsRoleAct { what: String, reason: String },

  #[error("A new {0} cannot start removed")]
  PostedRemoved(String),

  #[error("{0}s are removed, never deleted")]
  ListingTombstone(String),

  #[error("Removing or restoring {what} someone else posted is a role act: {reason}")]
  RemovalIsRoleAct { what: String, reason: String },

  #[error("Removing or restoring a listing someone else posted needs a reason")]
  StatusReasonRequired,

  #[error("A listing's status reason cannot exceed 500 bytes")]
  StatusReasonTooLong,

  #[error("Removing a listing changes its status and nothing else")]
  RemovalChangesContent,

  #[error("A removed {0} takes no change but a restore to active")]
  ChangeWhileRemoved(String),

  #[error("A listing removed by someone else is restored only by someone who could remove it")]
  RestoreOfAnothersRemoval,

  #[error("A listing its creator removed is restored only by its creator")]
  OwnRemovalRestoredByOther,

  #[error("A listing a moderator removed is restored only by a moderator: {0}")]
  ModeratorRemovalRestoredByOther(String),

  #[error("A listing may be linked only to the organisation its entry names")]
  LinkedToAnotherOrganisation,

  #[error("A listing's creator changes it with no grant, or with their moderation grant: {0}")]
  CreatorGrantNotModeration(String),
}

/// Every validation reason keeps the exact text it had when each zome built
/// it by hand: peers on an older build compare these strings, and so do the
/// tests and the UI.
#[cfg(test)]
mod validation_reason_tests {
  use super::*;

  fn reads(reason: impl std::fmt::Display, text: &str) {
    assert_eq!(reason.to_string(), text);
  }

  #[test]
  fn common_reasons_keep_their_text() {
    reads(
      CommonValidationError::DeleteOfNonCreation,
      "Original action for a delete must be a Create or Update action",
    );
    reads(
      CommonValidationError::DeletedPublicEntryMissing,
      "Original record for a delete of a public entry must contain an entry",
    );
    reads(
      CommonValidationError::UnknownAppEntry,
      "Original app entry must be one of the defined entry types for this zome",
    );
  }

  #[test]
  fn user_reasons_keep_their_text() {
    reads(UserValidationError::NameEmpty, "User name cannot be empty");
    reads(
      UserValidationError::InvalidUserType("advocate".into(), "creator".into()),
      "User Type must be 'advocate' or 'creator'.",
    );
    reads(
      UserValidationError::PictureInvalid,
      "User picture must be a valid image",
    );
    reads(UserValidationError::EmailInvalid, "Email is not valid");
    reads(
      UserValidationError::DeleteRefused,
      "User profile cannot be deleted",
    );
    reads(
      UserValidationError::UpdatesLinkDeleteRefused,
      "UserUpdates links cannot be deleted",
    );
    reads(
      UserValidationError::AgentsLinkFromForeignUser,
      "only a User's author may link agents to it",
    );
    reads(
      UserValidationError::AgentsLinkToForeignKey,
      "a UserAgents link must point to its author's own key",
    );
    reads(
      UserValidationError::MyUserLinkFromForeignKey,
      "a MyUser link must start at its author's own key",
    );
    reads(
      UserValidationError::MyUserLinkToForeignUser,
      "a MyUser link must point to a User its author wrote",
    );
    reads(UserValidationError::UpdateNotByAuthor, "a User is updated only by its author");
    reads(
      UserValidationError::IdentityLinkDeleteRefused,
      "UserAgents and MyUser links are never deleted",
    );
  }

  #[test]
  fn organization_reasons_keep_their_text() {
    reads(
      OrganizationValidationError::DeleteNotByCreator,
      "an organisation is deleted only by its creator",
    );
    reads(OrganizationValidationError::NameEmpty, "An organisation needs a name");
    reads(OrganizationValidationError::NameChanged, "An organisation's name never changes");
    reads(
      OrganizationValidationError::LogoInvalid,
      "Organization logo must be a valid image",
    );
    reads(
      OrganizationValidationError::EmailInvalid,
      "Email is not valid",
    );
    reads(
      OrganizationValidationError::UpdatesLinkDeleteRefused,
      "OrganizationUpdates links cannot be deleted",
    );
  }

  #[test]
  fn status_reasons_keep_their_text() {
    reads(StatusValidationError::EntityMissing, "a status names the record it belongs to");
    reads(
      StatusValidationError::EntityStatusLinkNotRoot,
      "An EntityStatus link points at a status's first record, not a revision",
    );
    reads(
      StatusValidationError::EntityStatusLinkOtherEntity,
      "An EntityStatus link starts at the record its status names",
    );
    reads(StatusValidationError::AllStatusesLinkTarget, "An AllStatuses link points at a status's first record");
    reads(StatusValidationError::AcceptedIndexTarget, "An AcceptedEntity link points at an entity's original record");
    reads(
      StatusValidationError::IndexTombstoneRefused("EntityStatus".into()),
      "EntityStatus links are never tombstoned: readers decide from the status records",
    );
    reads(StatusValidationError::EntityChanged, "a status keeps the record it belongs to");
    reads(
      StatusValidationError::OwnProfileRaised,
      "A profile is accepted, or given a temporary suspension, only by someone else; the one exception is the network's first administrator, on the root grant",
    );
    reads(
      StatusError::OwnProfileRaised,
      "Only another administrator or steward can accept your profile, or give it a temporary suspension",
    );
    reads(
      StatusValidationError::PendingForAnothersEntity,
      "an entity's first status is written by the entity's author",
    );
    reads(
      StatusValidationError::InvalidStatusType("bogus".into()),
      "Invalid status type: bogus",
    );
    reads(
      StatusValidationError::SuspendedWithoutReason,
      "Suspended status must have a reason",
    );
    reads(
      StatusValidationError::TemporarySuspensionWithoutTimestamp,
      "Temporarily suspended status must have a timestamp",
    );
    reads(
      StatusValidationError::IndefiniteSuspensionWithTimestamp,
      "Indefinitely suspended status must not have a timestamp",
    );
    reads(
      StatusValidationError::SuspensionEndsBeforeWritten,
      "a temporary suspension must end after the moment it is written",
    );
    reads(
      StatusValidationError::DeleteRefused,
      "Status cannot be deleted",
    );
    reads(
      StatusValidationError::UpdatesLinkDeleteRefused,
      "StatusUpdates links cannot be deleted",
    );
  }

  #[test]
  fn service_type_reasons_keep_their_text() {
    reads(
      ServiceTypeValidationError::NameEmpty,
      "ServiceType name cannot be empty",
    );
    reads(
      ServiceTypeValidationError::DescriptionEmpty,
      "ServiceType description cannot be empty",
    );
  }

  #[test]
  fn medium_of_exchange_reasons_keep_their_text() {
    reads(
      MediumOfExchangeValidationError::CodeEmpty,
      "MediumOfExchange code cannot be empty",
    );
    reads(
      MediumOfExchangeValidationError::NameEmpty,
      "MediumOfExchange name cannot be empty",
    );
    reads(
      MediumOfExchangeValidationError::InvalidExchangeType,
      "MediumOfExchange exchange_type must be either 'base' or 'currency'",
    );
    reads(
      MediumOfExchangeValidationError::KindChanged,
      "a medium of exchange keeps its code and exchange type; its name and description may change",
    );
  }

  #[test]
  fn request_reasons_keep_their_text() {
    reads(
      RequestValidationError::TitleEmpty,
      "Request title cannot be empty",
    );
    reads(
      RequestValidationError::DescriptionEmpty,
      "Request description cannot be empty",
    );
    reads(
      RequestValidationError::DescriptionTooLong,
      "Request description cannot exceed 1000 characters",
    );
    reads(
      RequestValidationError::UpdateOfNonRequest,
      "an update of a request replaces a request",
    );
  }

  #[test]
  fn offer_reasons_keep_their_text() {
    reads(
      OfferValidationError::TitleEmpty,
      "Offer title cannot be empty",
    );
    reads(
      OfferValidationError::DescriptionEmpty,
      "Offer description cannot be empty",
    );
    reads(
      OfferValidationError::DescriptionTooLong,
      "Offer description cannot exceed 1000 characters",
    );
    reads(
      OfferValidationError::UpdateOfNonOffer,
      "an update of an offer replaces an offer",
    );
  }

  #[test]
  fn exchange_reasons_keep_their_text() {
    use ExchangeValidationError as E;
    reads(
      E::NotACreate("listing".into()),
      "listing must be referenced by its Create",
    );
    reads(E::NoEntry("agreement".into()), "agreement has no entry");
    reads(CatalogueError::ListingLinksStay, "A listing's service type and mediums of exchange never change, so their links are never removed: remove or archive the listing instead");
    reads(ExchangeError::MediumRenamed, "This medium of exchange has been renamed since the page loaded: reload and propose again");
    reads(ExchangeError::ReturnOfferChanged, "The offer you named as the return has changed since the page loaded: reload and propose again");
    reads(ExchangeError::ListingRevised, "The listing has changed since this proposal was made: both of you need to agree its new terms, so propose again");
    reads(ExchangeError::ReturnOfferRevised, "The offer named as the return has changed since this proposal was made: propose again on its new terms");
    reads(ExchangeError::ServiceTypeRetired, "This listing's service type has been retired, so it takes no new proposals");
    reads(ExchangeError::MediumRetired, "This medium of exchange has been retired: choose another the listing names");
    reads(E::MediumRevisionOfOtherMedium, "an agreement's medium revision is a revision of its medium of exchange");
    reads(E::MediumLabelMismatch, "an agreement's medium label is the name of the medium revision it names");
    reads(E::ReturnOfferRevisionOfOtherOffer, "a service return's offer revision is a revision of its offer");
    reads(E::ListingRevisionOfOtherListing, "an agreement's listing revision is a revision of its listing");
    reads(
      E::TermGiftWithQuantity("primary".into()),
      "primary term of kind gift or tbd carries no quantity",
    );
    reads(
      E::TermGiftConforms("reciprocal".into()),
      "reciprocal term of kind gift or tbd conforms to nothing",
    );
    reads(
      E::TermWithoutSpecification("primary".into()),
      "primary term names no resource specification",
    );
    reads(
      E::TermQuantityNotDecimal {
        side: "primary".into(),
        problem: "a sign".into(),
      },
      "primary term quantity is not a decimal: a sign",
    );
    reads(
      E::TermQuantityInvalid("primary".into()),
      "primary term quantity must be positive with a unit",
    );
    reads(
      E::InterestForeignUser,
      "an interest names its own author's user",
    );
    reads(
      E::AgreementListingMismatch,
      "agreement and its interest name different listings",
    );
    reads(
      E::AgreementListingTypeMismatch,
      "agreement and its interest disagree on listing type",
    );
    reads(E::SelfExchange, "a member cannot exchange with themselves");
    reads(
      E::AgreementAuthorNotParty,
      "agreement author is neither the listing author nor the interested member",
    );
    reads(
      E::CounterpartyNotOtherParty,
      "counterparty is not the other party",
    );
    reads(
      E::PartiesMismatch,
      "provider and receiver do not match the listing type and its parties",
    );
    reads(E::PrimaryNotService, "primary term is the service provided");
    reads(
      E::ReciprocalNotReceived,
      "reciprocal term is what the provider receives",
    );
    reads(E::NoMedium, "agreement names no medium of exchange");
    reads(
      E::CounterByNonRecipient,
      "only the member a proposal was sent to may counter it",
    );
    reads(
      E::CounterNotAfterDecline,
      "a counter is written immediately after its decline",
    );
    reads(
      E::CounterDeclineOfOtherProposal,
      "a counter's decline must be of the proposal it counters",
    );
    reads(
      E::CounterDeclineAccepts,
      "a counter's decline must decline the proposal",
    );
    reads(
      E::CounterDeclineByOther,
      "a counter's decline must be written by the counter's author",
    );
    reads(
      E::CounterChangesParties,
      "a counter keeps the listing, the interest and the parties of the proposal it answers",
    );
    reads(E::MediumNotAMedium, "agreement's medium of exchange must be an original medium of exchange");
    reads(E::MediumNotOnListing, "agreement's medium of exchange must be one its listing names");
    reads(
      E::ReciprocalToBeDecided,
      "a new agreement's return is a service, a currency or a gift, not to be decided",
    );
    reads(E::CurrencyWithoutCurrencyMedium, "a currency return needs a currency medium of exchange");
    reads(E::CurrencyNotInMedium, "a currency return is in the agreement's medium of exchange");
    reads(E::ServiceWithoutServiceExchange, "a service return needs the Service Exchange medium");
    reads(E::GiftUnderWrongMedium, "a gift needs a base medium other than Service Exchange");
    reads(E::ReturnOfferMissing, "a service return names the offer of the member who gives it");
    reads(E::ReturnOfferUnexpected, "only a service return names an offer");
    reads(E::ReturnOfferNotAnOffer, "a service return's offer must be an original offer");
    reads(
      E::ReturnOfferNotGivers,
      "a service return's offer is written by the member who gives the return",
    );
    reads(E::ReturnOfferTitleMismatch, "a service return names its offer's title");
    reads(
      E::CounterChangesMediumOrTerms,
      "a counter keeps the medium of exchange and the terms text",
    );
    reads(
      E::CounterChangesServices,
      "a counter keeps both services; only the quantities may change",
    );
    reads(
      E::CounterChangesUnit,
      "a counter keeps each quantity's unit; only the amount may change",
    );
    reads(
      E::CounterChangesNothing,
      "a counter changes a quantity or the timeframe",
    );
    reads(
      E::ResponseByNonCounterparty,
      "only the counterparty responds to an agreement",
    );
    reads(
      E::ResponseToOwnProposal,
      "a member does not answer a proposal about their own interest, even standing for the listing",
    );
    reads(
      E::AlreadyResponded,
      "this member has already responded to this proposal",
    );
    reads(
      E::PartyEntryByNonParty("review".into()),
      "only a party to the agreement writes a review",
    );
    reads(E::RatingOutOfRange, "rating is 0 to 5");
    reads(
      E::UpdateRefused,
      "exchange records are append-only; nothing is updated",
    );
    reads(
      E::InterestWithdrawnByOther,
      "only the interested member withdraws their interest",
    );
    reads(
      E::DeleteRefused,
      "exchange records are append-only; only an interest is withdrawn",
    );
    reads(E::LinkDeleteRefused, "exchange links are never deleted");
    reads(
      E::LinkBaseNotActionHash("user".into()),
      "user link base is not an action hash",
    );
    reads(
      E::LinkTargetNotActionHash("review".into()),
      "review link target is not an action hash",
    );
    reads(
      E::CounterLinkEndsNotActionHashes,
      "counter link ends are not action hashes",
    );
    reads(
      E::CounterLinkByOther,
      "only the counter's author links a proposal to its counter",
    );
    reads(
      E::CounterLinkWrongTarget,
      "a counter link points at the counter-proposal that answers its base",
    );
  }

  #[test]
  fn invalid_turns_a_reason_into_an_invalid_verdict() {
    assert_eq!(
      invalid(OfferValidationError::TitleEmpty).unwrap(),
      ValidateCallbackResult::Invalid("Offer title cannot be empty".to_string())
    );
  }

  #[test]
  fn removal_reasons_keep_their_text() {
    use OrganizationValidationError as O;
    reads(
      O::RemovalNotOfMembership,
      "a removal names an organisation's member, coordinator or contact link",
    );
    reads(O::LeavingNotYourOwn, "leaving names your own link and proves the device is yours");
    reads(O::RemovalReasonTooLong(500), "a removal's reason is at most 500 bytes");
    reads(O::RemovalIsARecord, "a removal is a record: never updated or deleted");
    reads(
      O::MembershipTombstoneRefused,
      "an organisation's member, coordinator and contact links are never tombstoned; write a removal",
    );
    reads(
      O::RemovalLinkMismatch,
      "an OrganizationRemovals link runs from the organisation to a removal of one of its links, written by the remover",
    );
  }

  #[test]
  fn invitation_reasons_keep_their_text() {
    use InvitationValidationError as I;
    reads(I::NotByGrantHolder, "an invitation is written by the holder of the grant it rests on");
    reads(I::MemberRoleNotInvited, "member grants come with acceptance, not by invitation");
    reads(
      I::MembershipNeedsAddMembers("why".into()),
      "inviting someone to an organisation needs a grant that may add its members: why",
    );
    reads(I::UpdateRefused, "an invitation is never updated");
    reads(I::WithdrawnOnlyByInviter, "an invitation is withdrawn only by its inviter");
    reads(I::NotAnInvitation, "the invitation named is not an invitation");
    reads(I::Unreadable("bad bytes".into()), "the invitation named does not read as one: bad bytes");
    reads(I::AcceptedNotByHolder, "a grant accepted from an invitation is written by its holder");
    reads(I::OffersSomethingElse, "the invitation offers something else");
    reads(
      I::DeviceProofNotUserAgents,
      "the device proof is not a link from the invited person to a device",
    );
    reads(I::DeviceNotInvitees, "the device accepting is not the invited person's");
    reads(I::UsedBefore, "this device has already accepted this invitation");
    reads(
      I::TagCarriesNoInvitation,
      "the link's tag does not carry an invitation and a device proof",
    );
    reads(I::NetworkRoleNeedsConsent, "an administrator or steward accepts the role from an invitation");
    reads(
      I::IndexLinkMismatch,
      "an invitations link runs from the invited person to an invitation its inviter wrote",
    );
    reads(I::IndexTombstoneRefused, "an invitations link is never tombstoned; withdraw the invitation");
  }

  #[test]
  fn invitation_refusals_keep_their_text() {
    use AdministrationError as A;
    reads(A::UnknownRole("owner".into()), "Unknown role: owner");
    reads(A::InvitationNotOpen, "That invitation is no longer open");
    reads(
      A::InvitationTakenUp,
      "You have already taken up that invitation: returning needs a new one",
    );
    reads(A::CoordinatorRoleNeedsOrganisation, "a coordinator role names its organisation");
    reads(A::AdminLeavesByRemoval, "An administrator leaves only by remove_administrator");
    reads(
      A::AdminComesByInvitation,
      "An administrator accepts the role from an invitation: invite them instead",
    );
    reads(
      A::InvitationPredatesRemoval,
      "That invitation was written before you were removed: returning needs a new one",
    );
    reads(
      A::InvitationTooDeep,
      "An invitation from this grant would be too many invitations from the start of the network to count: invite from a grant nearer to it",
    );
    reads(
      OrganizationsError::CoordinatorRoleWithoutGrant,
      "an accepted coordinator role carries its grant",
    );
    reads(
      OrganizationsError::NotWithdrawable,
      "Only its creator withdraws an organisation, and only before it is approved",
    );
    reads(
      OrganizationsError::ListingsPaused,
      "This organisation is suspended or closed: its listings can only be removed until it is accepted again",
    );
  }

  #[test]
  fn grant_reasons_keep_their_text() {
    use GrantValidationError as G;
    reads(G::UnknownRole("owner".into()), "Unknown role: owner");
    reads(
      G::RootNotSignedByProgenitor,
      "the root grant is not signed by the progenitor key",
    );
    reads(
      G::RootNotWrittenByProgenitor,
      "the root grant is written by the progenitor",
    );
    reads(G::NotARoleGrant, "the grant named is not a role grant");
    reads(G::GrantHasNoEntry, "the grant named has no entry");
    reads(
      G::GrantUnreadable("bad bytes".into()),
      "the grant named does not read as one: bad bytes",
    );
    reads(
      G::NeedsGrant("Participate".into()),
      "this write needs a grant for Participate",
    );
    reads(
      G::HeldBySomeoneElse,
      "the grant carried is held by someone else",
    );
    reads(
      G::DoesNotCover {
        role: "member".into(),
        ability: "Administer".into(),
      },
      "a member grant does not cover Administer here",
    );
    reads(
      G::ChainNotCreatesAndUpdates,
      "an entity's chain holds creates and updates only",
    );
    reads(
      G::TagCarriesNoGrant,
      "the link's tag does not carry a grant",
    );
    reads(
      G::NeedsStewarding("steward".into()),
      "a steward grant needs the stewarding module, and this network does not have it",
    );
    reads(
      G::ScopeNotTaken("admin".into()),
      "a admin grant does not take a scope",
    );
    reads(
      G::ScopeNeeded("coordinator".into()),
      "a coordinator grant needs a scope",
    );
    reads(
      G::ProgenitorGrantsAdminsOnly,
      "the progenitor key grants the first administrators, nothing else",
    );
    reads(
      G::NotHolderOfParent,
      "a grant is written by the holder of the grant it rests on",
    );
    reads(
      G::MayNotGrant {
        granter: "member".into(),
        role: "admin".into(),
      },
      "a member may not grant admin here",
    );
    reads(
      G::RevocationNotByHolder,
      "a revocation is written by the holder of the grant it rests on",
    );
    reads(
      G::MayNotRevoke {
        authority: "steward".into(),
        role: "admin".into(),
      },
      "a steward may not revoke a admin grant here",
    );
    reads(
      G::IndexLinkNotByGranter,
      "an index link is written by the agent who wrote the grant",
    );
    reads(
      G::IndexHoldsOtherRole {
        index: "admin".into(),
        carried: "member".into(),
      },
      "this index holds admin grants, and the tag carries a member grant",
    );
    reads(
      G::IndexLinkTargetMismatch,
      "a grant index link points at the grant its tag carries",
    );
    reads(
      G::AgentIndexHoldsOthers,
      "an agent's grant index holds that agent's grants",
    );
    reads(
      G::HolderLinkBaseMismatch("admin".into()),
      "a admin index link starts at the grant's holder",
    );
    reads(
      G::RevocationLinkTarget,
      "a revocation link points at a revocation record",
    );
    reads(
      G::RevocationLinkNotByRevoker,
      "a revocation link is written by the revoker",
    );
    reads(
      G::RevocationLinkBase,
      "a revocation link starts at the grant it revokes",
    );
    reads(G::UpdateRefused, "a grant or a revocation is never updated");
    reads(
      G::DeleteRefused,
      "A grant or a revocation is a record and cannot be deleted; revoke a grant instead",
    );
    reads(
      G::IndexTombstoneRefused,
      "a grant index is a record and is never tombstoned",
    );
    reads(
      G::RosterTombstoneRefused,
      "an administrator roster link is never tombstoned: removing an administrator revokes their grant, and the roster lists only those whose grant stands",
    );
  }

  #[test]
  fn role_act_reasons_keep_their_text() {
    let why = || "the grant carried is held by someone else".to_string();
    let tail = ": the grant carried is held by someone else";
    reads(
      OfferValidationError::PostIsRoleAct(why()),
      &format!("Posting an offer is a role act{tail}"),
    );
    reads(
      OfferValidationError::ChangeIsRoleAct(why()),
      &format!("Changing an offer is a role act{tail}"),
    );
    reads(
      RequestValidationError::PostIsRoleAct(why()),
      &format!("Posting a request is a role act{tail}"),
    );
    reads(
      RequestValidationError::ChangeIsRoleAct(why()),
      &format!("Changing a request is a role act{tail}"),
    );
    reads(
      ServiceTypeValidationError::ChangeIsRoleAct(why()),
      &format!("Changing a service type is a role act{tail}"),
    );
    reads(
      ServiceTypeValidationError::CreateIsRoleAct(why()),
      &format!("Creating a service type is a role act{tail}"),
    );
    reads(
      MediumOfExchangeValidationError::ChangeIsRoleAct(why()),
      &format!("Changing a medium of exchange is a role act{tail}"),
    );
    reads(
      MediumOfExchangeValidationError::CreateIsRoleAct(why()),
      &format!("Creating a medium of exchange is a role act{tail}"),
    );
    reads(
      ExchangeValidationError::InterestIsRoleAct(why()),
      &format!("an interest is a role act{tail}"),
    );
    reads(
      ExchangeValidationError::InterestAlreadyLive,
      "this member already has an interest in this listing",
    );
    reads(
      ExchangeValidationError::AgreementIsRoleAct(why()),
      &format!("an agreement is a role act{tail}"),
    );
    reads(
      StatusValidationError::ChangeIsRoleAct(why()),
      &format!("a status change is a role act{tail}"),
    );
    reads(
      StatusValidationError::AcceptedIndexWithoutGrant(why()),
      &format!("the accepted index is written with an admin or steward grant{tail}"),
    );
    reads(
      OrganizationValidationError::EditIsRoleAct(why()),
      &format!("editing an organisation is a role act{tail}"),
    );
    reads(
      OrganizationValidationError::MembershipIsRoleAct {
        what: "members".into(),
        reason: why(),
      },
      &format!("changing an organisation's members is a role act{tail}"),
    );
    reads(
      OrganizationValidationError::ContactIsRoleAct(why()),
      &format!("naming an organisation's contact person is a role act{tail}"),
    );
    reads(
      OrganizationValidationError::RemovalIsRoleAct(why()),
      &format!("removing someone from an organisation is a role act{tail}"),
    );
    reads(
      MessagingValidationError::SendIsMemberAct(why()),
      &format!("Sending a message is a member act{tail}"),
    );
  }

  #[test]
  fn link_shape_reasons_keep_their_text() {
    reads(
      CommonValidationError::DeletedEntryMissing,
      "Original record for a delete must contain an entry",
    );
    reads(
      CommonValidationError::UpdatesLinkBase {
        name: "a UserUpdates".into(),
        kind: "a user".into(),
      },
      "a UserUpdates link starts at the original record of a user",
    );
    reads(
      CommonValidationError::UpdatesLinkTarget {
        name: "a UserUpdates".into(),
        kind: "a user".into(),
      },
      "a UserUpdates link points at an update of a user",
    );
    reads(
      CommonValidationError::UpdatesLinkOtherRecord("a UserUpdates".into()),
      "a UserUpdates link points at an update of the record it starts at",
    );
    reads(
      CommonValidationError::UpdatesLinkAuthor("a UserUpdates".into()),
      "a UserUpdates link is written by the author of the update it points at",
    );
    reads(
      StatusValidationError::EntityStatusLinkTarget,
      "An EntityStatus link points at a status record",
    );
    reads(
      StatusValidationError::EntityStatusLinkAuthor,
      "An EntityStatus link is written by the author of the status it points at",
    );
    // The link rules (#234): each problem as a refusal names its link type first.
    let link = |problem: LinkProblem| LinkValidationError::Refused { link: "X".into(), problem };
    reads(link(LinkProblem::NotAnAgent("base".into())), "X: the link's base must be an agent key");
    reads(link(LinkProblem::NotANamedPath("base".into())), "X: the link's base must be one of its named paths");
    reads(
      link(LinkProblem::NotOneOfPaths { which: "base".into(), paths: "a, b".into() }),
      "X: the link's base must be one of: a, b",
    );
    reads(link(LinkProblem::NotARecord("target".into())), "X: the link's target must be a record");
    reads(
      link(LinkProblem::NotACreateOrUpdate("target".into())),
      "X: the link's target must be a create or an update",
    );
    reads(
      link(LinkProblem::NotAnOriginal("target".into())),
      "X: the link's target must be an original record, not a revision",
    );
    reads(
      link(LinkProblem::WrongKind { which: "target".into(), kinds: "user or organization".into() }),
      "X: the link's target must be a user or organization",
    );
    reads(link(LinkProblem::TagNotEmpty), "X: this link's tag must be empty");
    reads(
      link(LinkProblem::NotAuthorOfEnd("base".into())),
      "X: only the author of the link's base may write this link",
    );
    reads(link(LinkProblem::NotOwnKey("base".into())), "X: the link's base must be its author's own key");
    reads(
      link(LinkProblem::PathHasNoAuthor("base".into())),
      "X: the link's base is a path, which has no author",
    );
    reads(link(LinkProblem::NeverTombstoned), "X: this link is never tombstoned");
    reads(link(LinkProblem::OnlyAuthorTombstones), "X: only the link's author may tombstone it");
    reads(
      link(LinkProblem::NotADecisionTag),
      "X: a status link's tag names the decision: approved, rejected or retired",
    );
    reads(link(LinkProblem::StatusUnreadable), "X: the status could not be read");
    reads(
      link(LinkProblem::TagNotStatusDecision),
      "X: the link's tag must name the status entry's decision",
    );
    reads(
      link(LinkProblem::StatusFromAnotherItem("service type".into())),
      "X: a status is linked only from the service type it decides",
    );
    reads(link(LinkProblem::ContactRoleLength(64)), "X: the contact role must be 1 to 64 bytes of text");
    reads(link(LinkProblem::ContactRoleNotText), "X: the contact role must be text");
    reads(link(LinkProblem::NotItsWeek(2974)), "X: an active listing is linked from the bucket of the week it was created in, week 2974");
    reads(link(LinkProblem::WeekTagNotAWeek), "X: a week link's tag must name a week");
    reads(link(LinkProblem::WeekNotOfItsTime(2980)), "X: a week link names the week it is written in or the one before, not week 2980");
    reads(link(LinkProblem::WeekTargetNotItsBucket(2974)), "X: a week link's target must be week 2974's bucket");
    reads(LinkValidationError::NothingWrites("X".into()), "X: nothing writes this link type");
    // One service type per listing, and its approval (#257).
    reads(ListingValidationError::NamesNoServiceType("An offer".into()), "An offer must name its service type");
    reads(
      ListingValidationError::ServiceTypeNotAnOriginal("A request".into()),
      "A request's service type must be the original record of a service type",
    );
    reads(ListingValidationError::PreviousUnreadable("offer".into()), "The offer this updates could not be read");
    let approval = |problem: ApprovalProblem| ListingValidationError::Approval { listing: "A request".into(), problem };
    reads(approval(ApprovalProblem::Missing("service type".into())), "A request must name the approval of its service type");
    reads(
      approval(ApprovalProblem::NotADecision("service type".into())),
      "A request names as its service type approval a record that is not a decision on a service type",
    );
    reads(
      approval(ApprovalProblem::Unreadable("service type".into())),
      "A request names a service type decision that could not be read",
    );
    reads(
      approval(ApprovalProblem::OfAnotherItem("service type".into())),
      "A request names the approval of another service type",
    );
    reads(
      approval(ApprovalProblem::NotAnApproval { decided: "rejected".into(), item: "service type".into() }),
      "A request names a decision that rejected its service type, not an approval",
    );
    let revision = |problem: RevisionProblem| ListingValidationError::Revision { listing: "An offer".into(), problem };
    reads(
      revision(RevisionProblem::ServiceTypeChanged),
      "An offer's service type cannot change; publish a new listing for a different one",
    );
    reads(revision(RevisionProblem::NoServiceTypeBefore), "An offer's previous revision names no service type");
    reads(revision(RevisionProblem::NoApprovalBefore), "An offer's previous revision names no service type approval");
    reads(revision(RevisionProblem::ApprovalChanged), "An offer's service type approval cannot change on an update");
    reads(
      revision(RevisionProblem::MediumsChanged),
      "An offer's mediums of exchange cannot change; publish a new listing for different ones",
    );
    reads(
      revision(RevisionProblem::MediumApprovalsChanged),
      "An offer's medium of exchange approvals cannot change on an update",
    );
    // A listing's mediums of exchange and their approvals (#234).
    let mediums = |problem: MediumsProblem| ListingValidationError::Mediums { listing: "A request".into(), problem };
    reads(mediums(MediumsProblem::TooMany(8)), "A request names at most 8 mediums of exchange");
    reads(
      mediums(MediumsProblem::ApprovalsDoNotMatch),
      "A request must name one approval for each medium of exchange, in the same order",
    );
    reads(mediums(MediumsProblem::Repeated), "A request names each medium of exchange once");
    reads(mediums(MediumsProblem::NoneNamed), "A request names at least one medium of exchange");
    reads(
      ListingValidationError::MediumNotAnOriginal("An offer".into()),
      "An offer's medium of exchange must be the original record of a medium of exchange",
    );
    reads(
      ListingValidationError::MediumLinkEndNotAnAction("medium".into()),
      "A listing's medium of exchange link must name the medium by action hash",
    );
    reads(
      ListingValidationError::MediumLinkJoinsAnotherKind,
      "A listing's medium of exchange link must join a listing of that kind",
    );
    reads(
      ListingValidationError::LinkedToAnotherMedium,
      "A listing may be linked only to a medium of exchange its entry names",
    );
    reads(
      ListingValidationError::LinkEndNotAnAction("listing".into()),
      "A listing's service type link must name the listing by action hash",
    );
    reads(
      ListingValidationError::LinkJoinsAnotherKind,
      "A listing's service type link must join a listing of that kind",
    );
    reads(ListingValidationError::LinkedListingUnreadable, "The listing this link names could not be read");
    reads(
      ListingValidationError::LinkedToAnotherServiceType,
      "A listing may be linked only to the service type its entry names",
    );
    reads(
      ListingValidationError::LinkedButNamesNone,
      "A listing that names no service type cannot be linked to one",
    );
    reads(
      RecordRuleValidationError::StatusIsPending,
      "a status entry records a decision, so it is never Pending",
    );
    reads(
      RecordRuleValidationError::StatusNotOfAnOriginal("service type".into()),
      "a status names the original record of a service type",
    );
    reads(
      RecordRuleValidationError::OnlyCreatorTombstones("request".into()),
      "only a request's creator tombstones it",
    );
    reads(
      RecordRuleValidationError::NeverTombstoned("service type".into()),
      "a service type is never tombstoned; a role holder retires it through its status",
    );
    reads(
      RecordRuleValidationError::StatusEdited,
      "A status entry is never edited; a later decision is a new status entry",
    );
    reads(
      RecordRuleValidationError::CatalogueTombstoned { item: "service type".into(), op: "Op".into() },
      "A service type and its statuses are never tombstoned; a role holder retires it through its status (Op)",
    );
    reads(
      OrganizationValidationError::MembershipLinkBase("members".into()),
      "a link to an organisation's members starts at the organisation",
    );
    reads(
      OrganizationValidationError::MembershipLinkTarget("coordinators".into()),
      "a link to an organisation's coordinators points at a user",
    );
  }

  #[test]
  fn messaging_reasons_keep_their_text() {
    use MessagingValidationError as M;
    reads(M::UpdateRefused, "Messaging entries cannot be updated");
    reads(
      M::CiphertextTooLong {
        len: 3841,
        limit: 3840,
      },
      "Encrypted message is 3841 bytes, over the 3840 byte limit",
    );
    reads(
      M::DeleteByNonAuthor,
      "Only the author of an entry may delete it",
    );
    reads(
      M::InboxLinkAuthor,
      "An Inbox link must be authored by the author of the message it points to",
    );
    reads(
      M::InboxLinkDeleteByNonAuthor,
      "Only the author of an Inbox link may delete it",
    );
    reads(
      M::InboxLinkTagNotEmpty(4),
      "An Inbox link's tag must be empty, and this one is 4 bytes",
    );
    reads(
      M::InboxLinkBase,
      "An Inbox link's base must be an agent key",
    );
    reads(
      M::InboxLinkTargetNotAction,
      "An Inbox link's target must be an action hash",
    );
    reads(
      M::InboxLinkTargetNotAppEntry,
      "An Inbox link's target must be an app entry",
    );
    reads(
      M::InboxLinkTargetMissingEntry,
      "An Inbox link's target record must contain its entry",
    );
    reads(
      M::InboxLinkTargetNotMessage,
      "An Inbox link's target must be an EncryptedMessage",
    );
  }

  #[test]
  fn timeframe_reasons_keep_their_text() {
    reads(
      TimeframeValidationError::EndsBeforeWritten,
      "a timeframe must end after the moment it is written",
    );
    reads(
      TimeframeValidationError::EndsTooLate(365),
      "a timeframe must end within 365 days of being written",
    );
    reads(
      TimeframeValidationError::StartsAfterEnd,
      "a timeframe must not start after it ends",
    );
  }

  #[test]
  fn listing_reasons_keep_their_text() {
    reads(
      ListingValidationError::TimeEstimateNotDecimal("a sign".into()),
      "a time estimate is not a decimal: a sign",
    );
    reads(
      ListingValidationError::AmountNotDecimal("a sign".into()),
      "an amount is not a decimal: a sign",
    );
    reads(
      ListingValidationError::AmountNotPositive,
      "an amount must be above zero",
    );
    reads(
      ListingValidationError::AmountWithoutUnit,
      "an amount must name its unit",
    );
  }

  /// Stewarding step 3: who posts for an organisation, changes, removes and restores.
  #[test]
  fn listing_authority_reasons_keep_their_text() {
    use ListingValidationError as L;
    let why = || "a member grant does not cover it".to_string();
    let offer = || "offer".to_string();
    reads(L::OrganisationGrantWithoutOrganisation(offer()), "offer's organisation grant needs an organisation");
    reads(L::OrganisationNotAnOriginal(offer()), "offer's organisation must be the original record of an organisation");
    reads(
      L::PostForOrganisationIsRoleAct { what: "an offer".into(), reason: why() },
      "Posting an offer for an organisation is a role act: a member grant does not cover it",
    );
    reads(L::OrganisationChanged(offer()), "offer's organisation is set when it is posted and never changes");
    reads(
      L::ChangeIsRoleAct { what: "an offer".into(), reason: why() },
      "Changing an offer is a role act: a member grant does not cover it",
    );
    reads(L::PostedRemoved(offer()), "A new offer cannot start removed");
    reads(L::ListingTombstone(offer()), "offers are removed, never deleted");
    reads(
      L::RemovalIsRoleAct { what: "an offer".into(), reason: why() },
      "Removing or restoring an offer someone else posted is a role act: a member grant does not cover it",
    );
    reads(L::StatusReasonRequired, "Removing or restoring a listing someone else posted needs a reason");
    reads(L::StatusReasonTooLong, "A listing's status reason cannot exceed 500 bytes");
    reads(L::RemovalChangesContent, "Removing a listing changes its status and nothing else");
    reads(L::ChangeWhileRemoved(offer()), "A removed offer takes no change but a restore to active");
    reads(
      L::RestoreOfAnothersRemoval,
      "A listing removed by someone else is restored only by someone who could remove it",
    );
    reads(L::OwnRemovalRestoredByOther, "A listing its creator removed is restored only by its creator");
    reads(
      L::ModeratorRemovalRestoredByOther(why()),
      "A listing a moderator removed is restored only by a moderator: a member grant does not cover it",
    );
    reads(L::LinkedToAnotherOrganisation, "A listing may be linked only to the organisation its entry names");
    reads(
      L::CreatorGrantNotModeration(why()),
      "A listing's creator changes it with no grant, or with their moderation grant: a member grant does not cover it",
    );
  }

  #[test]
  fn listing_side_reason_keeps_its_text() {
    reads(
      ExchangeValidationError::ListingSideCannotStand,
      "an agreement's listing side is its poster or holds ManageListings for the listing's organisation",
    );
  }
}
