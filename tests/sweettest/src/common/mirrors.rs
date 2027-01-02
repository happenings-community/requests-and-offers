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

// ── Paging mirrors ───────────────────────────────────────────

/// Mirror of `paging::PageInput`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PageInput {
    pub limit: Option<u16>,
    pub before: Option<PageKey>,
    pub since: Option<Timestamp>,
}

/// Mirror of `paging::PageKey`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PageKey {
    pub week: u32,
    pub timestamp: Timestamp,
    pub create_link_hash: ActionHash,
}

/// Mirror of `paging::PageItem<Record>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListedRecord {
    pub key: PageKey,
    pub original_action_hash: ActionHash,
    pub item: Record,
}

/// Mirror of `paging::Page<Record>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListedPage {
    pub items: Vec<ListedRecord>,
    pub next: Option<PageKey>,
}

/// The input of `get_requests_for_service_type` and `get_offers_for_service_type`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceTypePageInput {
    pub service_type_hash: ActionHash,
    pub page: PageInput,
}

impl ListedPage {
    pub fn records(self) -> Vec<Record> {
        self.items.into_iter().map(|listed| listed.item).collect()
    }
}
