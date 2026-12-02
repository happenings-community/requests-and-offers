//! Mirror structs for coordinator output types.
//!
//! Coordinator crates cannot be imported directly because they depend on `hdk`
//! which requires a WASM target.  Integrity crates cannot be linked together
//! because each emits C-level `__num_entry_types` / `__num_link_types` symbols
//! that conflict when multiple integrity crates are linked into one binary.
//!
//! These lightweight mirror structs replicate the serialisation shape so
//! Sweettest can deserialize zome call responses without importing any
//! integrity crate.

use holochain::prelude::*;
use serde::{Deserialize, Serialize};

// ── User mirrors ─────────────────────────────────────────────

/// Mirror of `User` from `users_organizations_integrity`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct User {
    pub name: String,
    pub nickname: String,
    pub bio: String,
    pub picture: Option<SerializedBytes>,
    pub user_type: String,
    pub email: String,
    pub phone: Option<String>,
    pub time_zone: String,
    pub location: String,
}
holochain_serialized_bytes::holochain_serial!(User);

// ── Organization mirrors ─────────────────────────────────────

/// Mirror of `Organization` from `users_organizations_integrity`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Organization {
    pub name: String,
    pub description: String,
    pub full_legal_name: String,
    pub logo: Option<SerializedBytes>,
    pub email: String,
    pub urls: Vec<String>,
    pub location: String,
    #[serde(default)]
    pub grant: Option<ActionHash>,
    /// Spike for #616: the organisation's claim.
    #[serde(default)]
    pub founding_keys: Option<Vec<AgentPubKey>>,
    #[serde(default)]
    pub founding_quorum: Option<u8>,
}
holochain_serialized_bytes::holochain_serial!(Organization);

// ── Administration mirrors ───────────────────────────────────

/// Mirror of `Status` from `administration_integrity`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Status {
    pub status_type: String,
    pub reason: Option<String>,
    /// A Holochain timestamp, in microseconds.
    pub suspended_until: Option<i64>,
    #[serde(default)]
    pub grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(Status);

// ── Grant mirrors ───────────────────────────

/// Mirror of `Authority` from `utils::grants`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Authority {
    Progenitor { signature: Signature },
    Grant(ActionHash),
    /// Spike for #616: a seat, written by its holder, citing an admin list that names them.
    List(ActionHash),
}

/// Mirror of `FounderSignature` from `utils::grants` (spike for #616).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FounderSignature {
    pub key: AgentPubKey,
    pub signature: Signature,
}

/// Mirror of `AdminList` from `utils::grants` (spike for #616).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdminList {
    pub scope: Option<ActionHash>,
    pub number: u32,
    pub members: Vec<AgentPubKey>,
    pub removed: Vec<CutOff>,
    pub previous: Option<ActionHash>,
    pub signatures: Vec<FounderSignature>,
}

/// Mirror of `CutOff` from `utils::grants` (spike for #616).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CutOff {
    pub agent: AgentPubKey,
    pub seq: u32,
    pub action: ActionHash,
}

/// Mirror of `AdminListBody` from `utils::grants` (spike for #616): what a list's
/// signers sign.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AdminListBody {
    pub dna_hash: DnaHash,
    pub purpose: String,
    pub scope: Option<ActionHash>,
    pub number: u32,
    pub members: Vec<AgentPubKey>,
    pub removed: Vec<CutOff>,
    pub previous: Option<ActionHash>,
}

/// Mirror of `LatestAdminList` from the administration coordinator (spike for #616).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum LatestAdminList {
    NoneYet,
    One { hash: ActionHash, list: AdminList },
    Contested { number: u32 },
    TooMany,
}

/// Mirror of `Unseated` from the administration coordinator (spike for #616).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Unseated {
    NeverTookSeat,
    DroppedEarlier,
    ChainNotSound,
    OrganizationNotAccepted,
}

/// Mirror of `utils::grants::ADMIN_LIST_PURPOSE`.
pub const ADMIN_LIST_PURPOSE: &str = "requests-and-offers admin list";

/// Mirror of `ChainStanding` from the administration coordinator (spike for #616).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChainStanding {
    pub forked: bool,
    pub invalid: bool,
    pub warrants: usize,
}

impl ChainStanding {
    /// The read-side rule: a grant by this agent counts only if this is true.
    pub fn sound(&self) -> bool {
        !self.forked && !self.invalid && self.warrants == 0
    }
}

/// Mirror of `RoleGrant` from `utils::grants`, registered in `administration_integrity`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoleGrant {
    pub role: String,
    pub holder: AgentPubKey,
    pub scope: Option<ActionHash>,
    pub authority: Authority,
}
holochain_serialized_bytes::holochain_serial!(RoleGrant);

/// Mirror of `RoleRevocation` from `utils::grants`, registered in `administration_integrity`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoleRevocation {
    pub grant: ActionHash,
    pub authority: ActionHash,
    pub reason: String,
}
holochain_serialized_bytes::holochain_serial!(RoleRevocation);

/// Mirror of `GrantBody` from `utils::grants`: what the progenitor signs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GrantBody {
    pub role: String,
    pub holder: AgentPubKey,
    pub scope: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(GrantBody);

// ── Service Type mirrors ──────────────────────────────────────

/// Mirror of `ServiceType` from `service_types_integrity`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ServiceType {
    pub name: String,
    pub description: String,
    pub technical: bool,
    #[serde(default)]
    pub grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(ServiceType);

// ── Request mirrors ───────────────────────────────────────────

/// Mirror of `Request` from `requests_integrity`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Request {
    pub title: String,
    pub description: String,
    pub contact_preference: String,
    #[serde(default)]
    pub timeframe: Option<Timeframe>,
    #[serde(default)]
    pub time_estimate_hours: Option<String>,
    #[serde(default)]
    pub amount: Option<Quantity>,
    pub time_preference: String,
    pub time_zone: Option<String>,
    pub interaction_type: String,
    pub links: Vec<String>,
    pub status: String,
    #[serde(default)]
    pub grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(Request);

/// Mirror of `TimeframePreset` from `utils` (#380).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TimeframePreset {
    WithinAFewDays,
    WithinTwoWeeks,
    WithinAMonth,
    Flexible,
}

/// Mirror of `Timeframe` from `utils` (#380). A `Timestamp` travels as
/// microseconds.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Timeframe {
    Preset(TimeframePreset),
    Dates { start: Option<i64>, end: i64 },
}

/// Mirror of `Quantity` from `utils::decimal`: an exact decimal string in a unit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Quantity {
    pub value: String,
    pub unit: String,
}

// ── Offer mirrors ─────────────────────────────────────────────

/// Mirror of `Offer` from `offers_integrity`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Offer {
    pub title: String,
    pub description: String,
    pub time_preference: String,
    pub time_zone: Option<String>,
    pub interaction_type: String,
    pub links: Vec<String>,
    #[serde(default)]
    pub timeframe: Option<Timeframe>,
    #[serde(default)]
    pub time_estimate_hours: Option<String>,
    #[serde(default)]
    pub amount: Option<Quantity>,
    pub status: String,
    #[serde(default)]
    pub grant: Option<ActionHash>,
}
holochain_serialized_bytes::holochain_serial!(Offer);

// ── Medium of Exchange mirrors ────────────────────────────────

/// Mirror of `MediumOfExchange` from `mediums_of_exchange_integrity`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MediumOfExchange {
    pub code: String,
    pub name: String,
    pub exchange_type: String,
    pub resource_spec_hrea_id: Option<String>,
}
holochain_serialized_bytes::holochain_serial!(MediumOfExchange);
