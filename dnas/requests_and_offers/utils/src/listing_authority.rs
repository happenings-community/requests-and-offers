//! Who may post, change, remove and restore a listing (stewarding step 3, rulings 29,
//! 38, 51, 52 and 53).
//!
//! One set of rules for requests and offers alike:
//!
//! - **Posting for an organisation.** A listing may name an organisation, by the
//!   original record of its `Organization`, together with the poster's grant for
//!   **PostForOrganisation** there (its coordinators, and every steward and
//!   administrator). The organisation and that grant are set when the listing is
//!   posted and never change, as the service type does not (#257).
//! - **Changing a listing.** Its creator; an administrator (Administer); or, for a
//!   listing that names an organisation, a holder of **ManageListings** for it. The
//!   listing is the organisation's, so its people carry on when the poster leaves.
//! - **Removing a listing.** Nothing on a chain is erased, so a listing is never
//!   tombstoned: it moves to `Removed`, with a reason. Its creator removes it with or
//!   without a reason. Anyone else needs ManageListings for its organisation, or the
//!   network ability **ModerateListings** (administrators, and stewards where the
//!   stewarding module is on), and must give a reason. A removal changes the status
//!   and nothing else.
//! - **Restoring.** `Removed` back to `Active`, changing nothing else. Whoever could
//!   remove it restores it, with a reason; a creator restores only a removal they
//!   made themselves, so a moderator's decision is not undone by the person it was
//!   about; and a removal the creator made themselves is theirs to undo, so nobody
//!   else puts a listing they withdrew back up. A removed listing takes no other
//!   change until it is restored.
//! - **A removal stands until a restore follows it.** Validation sees only the
//!   revision an update replaces, not which revision is latest, so a creator could
//!   link an older revision of their own again, or branch an edit from one. Readers
//!   therefore take a removal that no update follows (a restore is the only update
//!   validation lets follow one) over any newer revision: [`unanswered_removal`].
//!   The update link itself must point at a real revision of that listing:
//!   [`check_update_link`].
//!
//! What this cannot see, stated: validation cannot tell whether a grant was revoked
//! or its holder suspended since (ruling 59). Readers that show acts check that.

use hdk::prelude::*;

use crate::errors::{invalid, CommonValidationError, ListingValidationError};
use crate::grants::{chain_root, check_act, creator_of, Ability};
use crate::links::{writes, ORGANIZATION};

/// Longest reason a removal or restore may carry, in bytes.
pub const MAX_STATUS_REASON: usize = 500;

/// A listing's state. `Removed` was called `Deleted` before ruling 51; a listing
/// written under the old name still reads.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub enum ListingStatus {
  #[default]
  Active,
  Archived,
  #[serde(alias = "Deleted")]
  Removed,
}

/// What a listing's own words are called in a reason: "offer", "an offer".
#[derive(Debug, Clone, Copy)]
pub struct ListingNoun {
  pub kind: &'static str,
  pub with_article: &'static str,
}

pub const OFFER_NOUN: ListingNoun = ListingNoun { kind: "offer", with_article: "an offer" };
pub const REQUEST_NOUN: ListingNoun = ListingNoun { kind: "request", with_article: "a request" };

/// The fields of a listing these rules read.
#[derive(Debug, Clone, PartialEq)]
pub struct ListingFacts {
  pub organization: Option<ActionHash>,
  pub organization_grant: Option<ActionHash>,
  /// The grant the writer of this revision carries.
  pub grant: Option<ActionHash>,
  pub status: ListingStatus,
  pub status_reason: Option<String>,
}

/// The revision an update replaces, as the zome read it.
pub struct Replaced<'a> {
  /// The action this update replaces.
  pub action: &'a ActionHash,
  pub facts: ListingFacts,
  /// Whether this update leaves everything but the status, its reason and the
  /// writer's grant as the replaced revision had them.
  pub same_content: bool,
}

fn refuse(e: ListingValidationError) -> ExternResult<ValidateCallbackResult> {
  invalid(e)
}

fn has_reason(facts: &ListingFacts) -> bool {
  facts.status_reason.as_ref().is_some_and(|r| !r.trim().is_empty())
}

/// Whether `hash` is the original record of an organisation.
fn is_organisation(hash: &ActionHash) -> ExternResult<bool> {
  let record = must_get_valid_record(hash.clone())?;
  Ok(matches!(record.action().data, ActionData::Create(_)) && writes(record.action(), &ORGANIZATION)?)
}

/// Whoever may remove or restore someone else's listing: ModerateListings anywhere,
/// or ManageListings for the listing's organisation. `Err` carries the reason the
/// last check gave.
fn may_moderate(facts: &ListingFacts, author: &AgentPubKey) -> ExternResult<Result<(), String>> {
  let moderate = check_act(&facts.grant, author, &Ability::ModerateListings, &None)?;
  if moderate.is_ok() {
    return Ok(Ok(()));
  }
  if let Some(org) = &facts.organization {
    let manage = check_act(&facts.grant, author, &Ability::ManageListings, &Some(org.clone()))?;
    return Ok(manage.map(|_| ()).map_err(|e| e.to_string()));
  }
  Ok(moderate.map(|_| ()).map_err(|e| e.to_string()))
}

/// Whoever may change someone else's listing: an administrator, or ManageListings
/// for the listing's organisation.
fn may_edit(facts: &ListingFacts, author: &AgentPubKey) -> ExternResult<Result<(), String>> {
  let administer = check_act(&facts.grant, author, &Ability::Administer, &None)?;
  if administer.is_ok() {
    return Ok(Ok(()));
  }
  if let Some(org) = &facts.organization {
    let manage = check_act(&facts.grant, author, &Ability::ManageListings, &Some(org.clone()))?;
    return Ok(manage.map(|_| ()).map_err(|e| e.to_string()));
  }
  Ok(administer.map(|_| ()).map_err(|e| e.to_string()))
}

/// The rules above, for a create (`replaced` is `None`) or an update. The member
/// grant a create needs, and the field rules, are checked by the zome first.
pub fn check_listing_authority(
  noun: ListingNoun,
  new: &ListingFacts,
  author: &AgentPubKey,
  replaced: Option<Replaced>,
) -> ExternResult<ValidateCallbackResult> {
  let kind = noun.kind.to_string();
  if new.status_reason.as_ref().is_some_and(|r| r.len() > MAX_STATUS_REASON) {
    return refuse(ListingValidationError::StatusReasonTooLong);
  }

  let Some(replaced) = replaced else {
    if new.status == ListingStatus::Removed {
      return refuse(ListingValidationError::PostedRemoved(kind));
    }
    return match (&new.organization, &new.organization_grant) {
      (None, None) => Ok(ValidateCallbackResult::Valid),
      (None, Some(_)) => refuse(ListingValidationError::OrganisationGrantWithoutOrganisation(kind)),
      (Some(org), grant) => {
        if !is_organisation(org)? {
          return refuse(ListingValidationError::OrganisationNotAnOriginal(kind));
        }
        match check_act(grant, author, &Ability::PostForOrganisation, &Some(org.clone()))? {
          Ok(_) => Ok(ValidateCallbackResult::Valid),
          Err(reason) => refuse(ListingValidationError::PostForOrganisationIsRoleAct {
            what: noun.with_article.to_string(),
            reason: reason.to_string(),
          }),
        }
      }
    };
  };

  let before = &replaced.facts;
  if new.organization != before.organization || new.organization_grant != before.organization_grant {
    return refuse(ListingValidationError::OrganisationChanged(kind));
  }
  let is_creator = match creator_of(replaced.action)? {
    Ok(creator) => &creator == author,
    Err(reason) => return refuse(ListingValidationError::ChangeIsRoleAct {
      what: noun.with_article.to_string(),
      reason: reason.to_string(),
    }),
  };

  // A creator's change carries no grant, or their moderation grant, which an
  // administrator or steward who posted carries while the organisation is out (Sam,
  // 30 December). Any other grant would make the change count on the read side, where
  // a grant is asked only whether it stood, not what it covers.
  if is_creator && new.grant.is_some() {
    if let Err(reason) = check_act(&new.grant, author, &Ability::ModerateListings, &None)? {
      return refuse(ListingValidationError::CreatorGrantNotModeration(reason.to_string()));
    }
  }

  // A removed listing: restore it, or nothing.
  if before.status == ListingStatus::Removed {
    if new.status != ListingStatus::Active || !replaced.same_content {
      return refuse(ListingValidationError::ChangeWhileRemoved(kind));
    }
    let removed_by = must_get_valid_record(replaced.action.clone())?.action().author().clone();
    if is_creator {
      return if &removed_by == author {
        Ok(ValidateCallbackResult::Valid)
      } else {
        refuse(ListingValidationError::RestoreOfAnothersRemoval)
      };
    }
    // A creator's own withdrawal is theirs to undo.
    if matches!(creator_of(replaced.action)?, Ok(creator) if creator == removed_by) {
      return refuse(ListingValidationError::OwnRemovalRestoredByOther);
    }
    // A removal made with the network's moderation power is undone only with it: an
    // organisation's coordinators may not put back what a moderator took down.
    if check_act(&before.grant, &removed_by, &Ability::ModerateListings, &None)?.is_ok() {
      return match check_act(&new.grant, author, &Ability::ModerateListings, &None)? {
        Ok(_) if has_reason(new) => Ok(ValidateCallbackResult::Valid),
        Ok(_) => refuse(ListingValidationError::StatusReasonRequired),
        Err(reason) => refuse(ListingValidationError::ModeratorRemovalRestoredByOther(reason.to_string())),
      };
    }
    return match may_moderate(new, author)? {
      Ok(()) if has_reason(new) => Ok(ValidateCallbackResult::Valid),
      Ok(()) => refuse(ListingValidationError::StatusReasonRequired),
      Err(reason) => refuse(ListingValidationError::RemovalIsRoleAct { what: noun.with_article.to_string(), reason }),
    };
  }

  // Removing: the status and its reason, nothing else.
  if new.status == ListingStatus::Removed {
    if !replaced.same_content {
      return refuse(ListingValidationError::RemovalChangesContent);
    }
    if is_creator {
      return Ok(ValidateCallbackResult::Valid);
    }
    return match may_moderate(new, author)? {
      Ok(()) if has_reason(new) => Ok(ValidateCallbackResult::Valid),
      Ok(()) => refuse(ListingValidationError::StatusReasonRequired),
      Err(reason) => refuse(ListingValidationError::RemovalIsRoleAct { what: noun.with_article.to_string(), reason }),
    };
  }

  // Any other change, archiving included.
  if is_creator {
    return Ok(ValidateCallbackResult::Valid);
  }
  match may_edit(new, author)? {
    Ok(()) => Ok(ValidateCallbackResult::Valid),
    Err(reason) => refuse(ListingValidationError::ChangeIsRoleAct { what: noun.with_article.to_string(), reason }),
  }
}

/// A listing is removed, never tombstoned (ruling 51).
pub fn refuse_listing_tombstone(noun: ListingNoun) -> ExternResult<ValidateCallbackResult> {
  refuse(ListingValidationError::ListingTombstone(noun.kind.to_string()))
}

/// The one field a link rule needs: the organisation a listing names. Decoding into
/// this rather than the listing type keeps the rule shared.
#[derive(Serialize, Deserialize, Debug, Clone, SerializedBytes)]
pub struct ListingOrganisation {
  #[serde(default)]
  pub organization: Option<ActionHash>,
}

/// A link between a listing and an organisation joins a listing to the organisation
/// its own entry names.
pub fn check_listing_organisation_link(listing: &AnyLinkableHash, organisation: &AnyLinkableHash) -> ExternResult<ValidateCallbackResult> {
  let (Some(listing), Some(organisation)) = (listing.clone().into_action_hash(), organisation.clone().into_action_hash()) else {
    return refuse(ListingValidationError::LinkedToAnotherOrganisation);
  };
  let record = must_get_valid_record(listing)?;
  let named: Option<ListingOrganisation> = record.entry().to_app_option().ok().flatten();
  match named.and_then(|n| n.organization) {
    Some(org) if org == organisation => Ok(ValidateCallbackResult::Valid),
    _ => refuse(ListingValidationError::LinkedToAnotherOrganisation),
  }
}

/// The rule for `OfferUpdates` and `RequestUpdates`, beyond their shape (both ends
/// listing records, written by the target's author). Readers take these links to find
/// a listing's revisions, so a link must start at the listing's original `Create` and
/// point at an `Update` in the chain that `Create` roots: not at the original itself,
/// and not at a revision of another listing.
pub fn check_update_link(base: &AnyLinkableHash, target: &AnyLinkableHash, name: &str, kind: &str) -> ExternResult<ValidateCallbackResult> {
  let (Some(base), Some(target)) = (base.clone().into_action_hash(), target.clone().into_action_hash()) else {
    return invalid(CommonValidationError::UpdatesLinkTarget { name: name.to_string(), kind: kind.to_string() });
  };
  if !matches!(must_get_valid_record(base.clone())?.action().data, ActionData::Create(_)) {
    return invalid(CommonValidationError::UpdatesLinkBase { name: name.to_string(), kind: kind.to_string() });
  }
  if !matches!(must_get_valid_record(target.clone())?.action().data, ActionData::Update(_)) {
    return invalid(CommonValidationError::UpdatesLinkTarget { name: name.to_string(), kind: kind.to_string() });
  }
  match chain_root(&target)? {
    Ok((root, _)) if root == base => Ok(ValidateCallbackResult::Valid),
    Ok(_) => invalid(CommonValidationError::UpdatesLinkOtherRecord(name.to_string())),
    Err(reason) => invalid(reason),
  }
}

/// When `revision` is a removal that no counted update follows, its timestamp. A
/// restore is the only update validation lets follow a removal, so a removal with no
/// update is standing, whatever newer revision a link points at. A restore whose
/// author did not count when they wrote it (ruling 61), such as one written past the
/// app by a moderator since suspended or revoked, does not answer the removal either:
/// otherwise it would end the removal's standing while counting for nothing, and an
/// edit branched from before the removal would read as the latest.
/// A restore not yet readable here does not answer it either, so the listing reads
/// removed until the restore arrives.
fn unanswered_removal(creator: Option<&AgentPubKey>, revision: &ActionHash) -> ExternResult<Option<Timestamp>> {
  let Some(Details::Record(details)) = get_details(revision.clone(), GetOptions::default())? else {
    return Ok(None);
  };
  let status: Option<ListingStatusOnly> = details.record.entry().to_app_option().ok().flatten();
  if status.map(|s| s.status) != Some(ListingStatus::Removed) {
    return Ok(None);
  }
  for update in &details.updates {
    // An update this node knows of but cannot read yet does not answer the removal:
    // until it arrives the listing reads removed, rather than failing to read.
    if get(update.action_address().clone(), GetOptions::default())?.is_none() {
      continue;
    }
    if revision_counts(creator, update.action_address())? {
      return Ok(None);
    }
  }
  Ok(Some(details.record.action().timestamp()))
}

/// The revision readers take as a listing's latest, from its root and the targets of
/// its update links (with their timestamps): a removal no update follows, the newest
/// if there are several; otherwise the newest link's target; otherwise the root. Only
/// revisions whose author counted when they wrote them are taken (ruling 61): an edit,
/// removal or restore written past the app by someone suspended or no longer holding
/// the grant it names is valid but not shown. The root always stands.
pub fn latest_revision(root: ActionHash, links: &[Link]) -> ExternResult<ActionHash> {
  let creator = get(root.clone(), GetOptions::default())?.map(|r| r.action().author().clone());
  let mut standing: Option<(Timestamp, ActionHash)> = None;
  for link in links {
    let Some(hash) = link.target.clone().into_action_hash() else { continue };
    if let Some(at) = unanswered_removal(creator.as_ref(), &hash)? {
      if standing.as_ref().map_or(true, |(newest, _)| at > *newest) && revision_counts(creator.as_ref(), &hash)? {
        standing = Some((at, hash));
      }
    }
  }
  if let Some((_, hash)) = standing {
    return Ok(hash);
  }
  let mut newest_first: Vec<&Link> = links.iter().collect();
  newest_first.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
  for link in newest_first {
    let Some(hash) = link.target.clone().into_action_hash() else { continue };
    if revision_counts(creator.as_ref(), &hash)? {
      return Ok(hash);
    }
  }
  Ok(root)
}

/// The fields a reader needs to judge who could write a revision.
#[derive(Serialize, Deserialize, Debug, Clone, SerializedBytes)]
struct RevisionCredit {
  #[serde(default)]
  grant: Option<ActionHash>,
  #[serde(default)]
  organization: Option<ActionHash>,
  #[serde(default)]
  status: ListingStatus,
}

/// Whether a listing revision's author counted when they wrote it (ruling 61). One
/// carrying a grant: its author held that grant, in standing, then. One without: its
/// creator's own edit, which counts if they, and an organisation's listing's
/// organisation, were accepted then.
///
/// A removal is the one change an organisation's people may make while it is out
/// (suspended, closed or rejected): its creator's, or a coordinator's on their
/// ManageListings grant, counts whether or not the organisation was accepted then,
/// so long as its author was. Every other edit waits for the organisation.
///
/// A revision this node cannot read yet (linked, but its record not arrived) is an
/// error, not "did not count": counting it out would fall back to an older revision,
/// so a removal still on its way would read as the listing active again. The lists
/// leave such a listing out, and a call on it is refused, until the record arrives.
fn revision_counts(creator: Option<&AgentPubKey>, revision: &ActionHash) -> ExternResult<bool> {
  let record = get(revision.clone(), GetOptions::default())?
    .ok_or_else(|| crate::errors::CommonError::RecordNotFound(format!("listing revision {revision}")))?;
  let credit = record
    .entry()
    .to_app_option::<RevisionCredit>()
    .map_err(crate::errors::CommonError::Serialize)?
    .ok_or_else(|| crate::errors::CommonError::EntryNotFound(format!("listing revision {revision} has no entry")))?;
  let author = record.action().author();
  let at = record.action().timestamp();
  let removal = credit.status == ListingStatus::Removed;
  match credit.grant {
    Some(grant) if removal => crate::grants::author_counted_for_removal_at(&grant, author, at),
    Some(grant) => crate::grants::author_counted_at(&grant, author, at),
    None => {
      if Some(author) != creator || !crate::grants::agent_accepted_then(author, at)? {
        return Ok(false);
      }
      match credit.organization {
        Some(_) if removal => Ok(true),
        Some(organization) => crate::grants::accepted_then("organizations", &organization, at),
        None => Ok(true),
      }
    }
  }
}

/// Whether a listing may appear in a public list: one posted for an organisation
/// appears only while that organisation is accepted, and only if it was accepted
/// when the listing was posted. A suspended, closed or rejected organisation's
/// listings leave every public list and come back when it is accepted again; one
/// posted while it was out (past the app, which refuses it) never appears. `root`
/// is the listing's original record, which names its organisation for good.
pub fn shown_publicly(root: &Record) -> ExternResult<bool> {
  match organisation_of(root) {
    None => Ok(true),
    Some(organisation) => {
      Ok(crate::grants::organisation_accepted_now(&organisation)? && posted_while_accepted(root, &organisation)?)
    }
  }
}

fn organisation_of(record: &Record) -> Option<ActionHash> {
  let named: Option<ListingOrganisation> = record.entry().to_app_option().ok().flatten();
  named.and_then(|n| n.organization)
}

/// Whether the organisation a listing names was accepted when the listing was posted.
fn posted_while_accepted(root: &Record, organisation: &ActionHash) -> ExternResult<bool> {
  crate::grants::accepted_then("organizations", organisation, root.action().timestamp())
}

/// [`shown_publicly`] for a listing known by any of its revisions: its original is
/// read first. One whose original cannot be read is not shown.
pub fn revision_shown_publicly(revision: &ActionHash) -> ExternResult<bool> {
  let root = crate::resolve_chain_root(revision.clone());
  match get(root, GetOptions::default())? {
    Some(record) => shown_publicly(&record),
    None => Ok(false),
  }
}

/// The records of a public list, less those [`shown_publicly`] leaves out. A listing
/// that names no organisation costs nothing; whether an organisation is accepted now
/// is asked once per organisation; one whose check fails is left out, as the list
/// readers leave out a listing they cannot read.
pub fn keep_public(records: Vec<Record>) -> Vec<Record> {
  keep(records, false)
}

/// The records of an organisation's own page. Its coordinators, and administrators
/// and stewards, see its listings while it is out, so they can remove them; anyone
/// else sees them as a public list would. A listing posted while it was out is left
/// out for everyone.
pub fn keep_for_organisation_page(records: Vec<Record>, organisation: &ActionHash) -> Vec<Record> {
  let insider = crate::grants::can_i(Ability::ModerateListings, None).ok().flatten().is_some()
    || crate::grants::can_i_to_remove(Ability::ManageListings, Some(organisation.clone()))
      .ok()
      .flatten()
      .is_some();
  keep(records, insider)
}

/// The records of a person's own listings, seen by someone else: as a public list.
/// Seen by the person themselves (My Listings), all of them, so they can remove one
/// while its organisation is out.
pub fn keep_for_viewer(records: Vec<Record>, viewer_is_owner: bool) -> Vec<Record> {
  if viewer_is_owner {
    records
  } else {
    keep_public(records)
  }
}

fn keep(records: Vec<Record>, while_out_too: bool) -> Vec<Record> {
  let mut accepted_now: std::collections::HashMap<ActionHash, bool> = std::collections::HashMap::new();
  records
    .into_iter()
    .filter(|record| {
      let Some(organisation) = organisation_of(record) else {
        return true;
      };
      let verdict = (|| -> ExternResult<bool> {
        if !while_out_too {
          let now = match accepted_now.get(&organisation) {
            Some(known) => *known,
            None => {
              let known = crate::grants::organisation_accepted_now(&organisation)?;
              accepted_now.insert(organisation.clone(), known);
              known
            }
          };
          if !now {
            return Ok(false);
          }
        }
        let root = crate::resolve_chain_root(record.action_address().clone());
        match get(root, GetOptions::default())? {
          Some(root) => posted_while_accepted(&root, &organisation),
          None => Ok(false),
        }
      })();
      match verdict {
        Ok(shown) => shown,
        Err(e) => {
          warn!("leaving a listing out of a list: its organisation could not be read ({e:?})");
          false
        }
      }
    })
    .collect()
}

/// The grant a listing's creator carries on a change while its organisation is out:
/// the network's moderation power, if they hold it. A creator's change carries no
/// grant otherwise, and one made while the organisation is out never counts (a poster
/// of a paused organisation only removes). Administrators and stewards act as usual
/// (Sam, 30 December), so one who is also the poster carries their grant, and the
/// change counts as any administrator's would. `None` when the organisation is
/// accepted, or the listing names none.
pub fn creator_grant_while_out(organization: &Option<ActionHash>) -> ExternResult<Option<ActionHash>> {
  let Some(organisation) = organization else {
    return Ok(None);
  };
  if crate::grants::organisation_accepted_now(organisation)? {
    return Ok(None);
  }
  crate::grants::can_i(Ability::ModerateListings, None)
}

/// While a listing's organisation is out (suspended, closed or rejected), the app
/// lets its people only remove its listings: a new listing, an edit, archiving and
/// restoring wait until it is accepted again, since the read side would not show
/// them. An administrator or steward (ModerateListings) is not held back, except
/// from posting: `posting` refuses everyone.
pub fn refuse_while_organisation_out(organization: &Option<ActionHash>, posting: bool) -> ExternResult<()> {
  let Some(organisation) = organization else {
    return Ok(());
  };
  if crate::grants::organisation_accepted_now(organisation)? {
    return Ok(());
  }
  if !posting && crate::grants::can_i(Ability::ModerateListings, None)?.is_some() {
    return Ok(());
  }
  Err(crate::errors::OrganizationsError::ListingsPaused.into())
}

/// The one field a reader needs to leave a removed listing out.
#[derive(Serialize, Deserialize, Debug, Clone, SerializedBytes)]
pub struct ListingStatusOnly {
  #[serde(default)]
  pub status: ListingStatus,
}

/// Whether a listing's latest revision is removed, asked of the zome that holds
/// it (`"offers"` or `"requests"`), for lists kept by other zomes (service types,
/// mediums of exchange). A removed listing leaves every public list (ruling 51).
///
/// A latest revision that is missing or does not decode is an error, not "not
/// removed": the lists leave out a listing whose state they cannot read.
pub fn listing_is_removed(zome: &str, listing: ActionHash) -> ExternResult<bool> {
  Ok(listing_status(zome, listing)? == ListingStatus::Removed)
}

/// Whether a listing's latest revision is active: neither archived nor removed.
pub fn listing_is_active(zome: &str, listing: ActionHash) -> ExternResult<bool> {
  Ok(listing_status(zome, listing)? == ListingStatus::Active)
}

/// The status on a listing's latest revision; an error when it cannot be read.
fn listing_status(zome: &str, listing: ActionHash) -> ExternResult<ListingStatus> {
  let function = match zome {
    "offers" => "get_latest_offer_record",
    "requests" => "get_latest_request_record",
    other => return Err(crate::errors::CommonError::InvalidData(format!("no listings in {other}")).into()),
  };
  let latest: Option<Record> = crate::external_local_call(function, zome, listing.clone())?;
  let record = latest.ok_or_else(|| crate::errors::CommonError::EntryNotFound(format!("listing {listing}")))?;
  let state = record
    .entry()
    .to_app_option::<ListingStatusOnly>()
    .map_err(crate::errors::CommonError::Serialize)?
    .ok_or_else(|| crate::errors::CommonError::EntryNotFound(format!("listing {listing} has no entry")))?;
  Ok(state.status)
}
