import type { ActionHash } from '@holochain/client';

export type UserType = 'creator' | 'advocate';

export type StatusType =
  | 'pending'
  | 'accepted'
  | 'rejected'
  | 'archived'
  | 'suspended temporarily'
  | 'suspended indefinitely';

export type UserInDHT = {
  name: string;
  nickname: string;
  bio?: string;
  picture?: Uint8Array;
  user_type: UserType;
  email: string;
  phone?: string;
  time_zone?: string;
  location?: string;
};

export type StatusInDHT = {
  status_type: StatusType;
  reason?: string;
  /** When a temporary suspension ends: a Holochain timestamp, in microseconds. */
  suspended_until?: number | null;
  /**
   * The original record of the user or organisation the status belongs to. Written by
   * the coordinator zome; a client never sets it.
   */
  entity?: Uint8Array | null;
};

export type OrganizationInDHT = {
  name: string;
  description: string;
  /** Also known as, or trading as (#107). The official name, `name`, never changes. */
  also_known_as?: string | null;
  logo?: Uint8Array;
  email: string;
  urls: string[];
  location: string;
};

export enum AdministrationEntity {
  Network = 'network',
  Users = 'users',
  Organizations = 'organizations'
}

export type ContactPreference = 'Email' | 'Phone' | { Other: string };

export type TimePreference =
  | 'Morning'
  | 'Afternoon'
  | 'Evening'
  | 'NoPreference'
  | { Other: string };

// Helper functions for preference types
export const ContactPreferenceHelpers = {
  isOther: (pref: ContactPreference): pref is { Other: string } =>
    typeof pref === 'object' && 'Other' in pref,

  createOther: (value: string): { Other: string } => ({ Other: value }),

  getValue: (pref: ContactPreference): string =>
    typeof pref === 'object' && 'Other' in pref ? pref.Other : (pref as string),

  getDisplayValue: (pref: ContactPreference): string =>
    typeof pref === 'object' && 'Other' in pref ? pref.Other || 'Other' : (pref as string)
};

export const TimePreferenceHelpers = {
  isOther: (pref: TimePreference): pref is { Other: string } =>
    typeof pref === 'object' && 'Other' in pref,

  createOther: (value: string): { Other: string } => ({ Other: value }),

  getValue: (pref: TimePreference): string =>
    typeof pref === 'object' && 'Other' in pref ? pref.Other : (pref as string),

  // The label the forms offer, never the enum: pages read "NoPreference" before (F4).
  getDisplayValue: (pref: TimePreference): string =>
    typeof pref === 'object' && 'Other' in pref
      ? pref.Other || 'Other'
      : pref === 'NoPreference'
        ? 'No Preference'
        : (pref as string)
};

export enum InteractionType {
  Virtual = 'Virtual',
  InPerson = 'InPerson'
}

/**
 * A listing's state. Nothing on a chain is erased, so a listing is removed, never
 * deleted (ruling 51): Removed hides it from every public list and keeps it, with who
 * removed it and why, for its creator. Entries written before the rename read as Removed.
 */
export enum ListingStatus {
  Active = 'Active',
  Archived = 'Archived',
  Removed = 'Removed'
}

/**
 * The fields every listing carries for posting in an organisation's name and for
 * removal (stewarding step 3). The organisation and its grant are set when the listing
 * is posted and never change; `status_reason` says why it was removed or restored.
 */
type ListingAuthority = {
  organization?: ActionHash | null;
  organization_grant?: ActionHash | null;
  status_reason?: string | null;
};

/** How soon, as a preset (#380). A preset's due date is counted from acceptance. */
export type TimeframePreset = 'WithinAFewDays' | 'WithinTwoWeeks' | 'WithinAMonth' | 'Flexible';

/**
 * When a listing is needed or offered, or an agreement delivered (#380): a preset, or a
 * window of dates whose `end` is its due date. Dates are Holochain timestamps, in
 * microseconds.
 */
export type Timeframe =
  | { Preset: TimeframePreset }
  | { Dates: { start: number | null; end: number } };

/**
 * A listing's figures (#380). `time_estimate_hours` is an **estimate** of the time the
 * task takes, an exact decimal string; zero is no estimate (F19): it describes the task and is never
 * exchanged. The hours an agreement's service is measured in start from it. `amount` is
 * what the listing asks or offers in **payment**, in a unit: the name of a medium of
 * exchange, as on an agreement (a currency, or a time-bank medium). Hours as payment are
 * an amount, never the estimate.
 */
type ListingFigures = {
  timeframe?: Timeframe | null;
  time_estimate_hours?: string | null;
  amount?: ExchangeQuantity | null;
};

export type RequestInDHT = ListingFigures &
  ListingAuthority & {
    title: string;
    description: string;
    contact_preference: ContactPreference;
    time_preference: TimePreference;
    time_zone?: string;
    interaction_type: InteractionType;
    links: string[];
    status: ListingStatus;
  };

export type OfferInDHT = ListingFigures &
  ListingAuthority & {
    title: string;
    description: string;
    time_preference: TimePreference;
    time_zone?: string;
    interaction_type: InteractionType;
    links: string[];
    status: ListingStatus;
  };

export type ServiceTypeInDHT = {
  name: string;
  description: string;
  technical: boolean;
};

// Input types for coordinator layer (include service type hashes for linking)
export type RequestInput = RequestInDHT & {
  /** A listing names one service. The plural lives on the agreement. */
  service_type_hash: ActionHash;
  medium_of_exchange_hashes: ActionHash[];
  organization?: ActionHash;
};

export type OfferInput = OfferInDHT & {
  /** A listing names one service. The plural lives on the agreement. */
  service_type_hash: ActionHash;
  medium_of_exchange_hashes: ActionHash[];
  organization?: ActionHash;
};

// ============================================================================
// EXCHANGES
// See documentation/architecture/EXCHANGE_RECORD.md. Six append-only entries;
// status is derived by the zome and never stored.
// ============================================================================

export type ListingType = 'Request' | 'Offer';
export type ExchangeDirection = 'Provide' | 'Receive';
export type ResourceKind = 'Service' | 'Currency' | 'Gift' | 'Tbd';

/**
 * An amount in a unit. `value` is a decimal string such as "12.50", never a
 * float: see `$lib/utils/decimal` for the accepted spelling and the exact
 * comparison, and `decimal_problem` in `utils::decimal` for the rule that
 * validates it.
 */
export type ExchangeQuantity = {
  value: string;
  unit: string;
};

export type ExchangeTerm = {
  direction: ExchangeDirection;
  resource_conforms_to: string;
  resource_kind: ResourceKind;
  quantity: ExchangeQuantity | null;
};

export type InterestInDHT = {
  listing: ActionHash;
  listing_type: ListingType;
  user: ActionHash;
};

export type AgreementInDHT = {
  listing: ActionHash;
  listing_type: ListingType;
  interest: ActionHash;
  counterparty: ActionHash;
  provider: ActionHash;
  receiver: ActionHash;
  primary: ExchangeTerm;
  reciprocal: ExchangeTerm;
  /** The medium's name when the agreement was written: display text. */
  medium: string;
  /** The medium, by its root hash, which the listing names (#234). */
  medium_hash: ActionHash;
  /** Under Service Exchange, the giver's offer the return is; otherwise null. */
  reciprocal_offer: ActionHash | null;
  /** The medium revision `medium` is read from; null for the original. */
  medium_revision?: ActionHash | null;
  /** The revision of the return's offer its title is read from; null for the original. */
  reciprocal_offer_revision?: ActionHash | null;
  /** The listing revision the agreement was made against; null for the original. */
  listing_revision?: ActionHash | null;
  terms: string;
  delivery_timeframe: Timeframe;
  /** Set on a counter-proposal: the proposal it answers and the decline that closed it (#333). */
  counters: Countering | null;
};

/** Which proposal a counter answers, and the decline that closed it. */
export type Countering = {
  agreement: ActionHash;
  decline: ActionHash;
};

export type ResponseInDHT = {
  agreement: ActionHash;
  accepted: boolean;
  note: string;
};

export type CompletionInDHT = {
  agreement: ActionHash;
};

export type ReviewInDHT = {
  agreement: ActionHash;
  rating: number;
  on_time: boolean;
  as_agreed: boolean;
  comment: string;
};

export type CancellationInDHT = {
  agreement: ActionHash;
  note: string;
};

/**
 * Every exchange status, in one place.
 *
 * The list exists so the places where status actually decides something — what a card
 * says, and whose turn it is — can switch over it exhaustively with a `never` check, and
 * fail to compile when a status is added. Keeping separate lists of "terminal" states
 * beside each of them is how one gets forgotten.
 */
export const EXCHANGE_STATUSES = [
  'Proposed',
  'Agreed',
  'OneSideDone',
  'Complete',
  'Reviewed',
  'Declined',
  'Cancelled'
] as const;

export type ExchangeStatus =
  | 'Proposed'
  | 'Agreed'
  | 'OneSideDone'
  | 'Complete'
  | 'Reviewed'
  | 'Declined'
  | 'Cancelled';

/** The zome's read model for one exchange: the agreement and its children. */
export type ExchangeReadModel = {
  agreement: import('@holochain/client').Record;
  response: import('@holochain/client').Record | null;
  provider_completion: import('@holochain/client').Record | null;
  receiver_completion: import('@holochain/client').Record | null;
  provider_review: import('@holochain/client').Record | null;
  receiver_review: import('@holochain/client').Record | null;
  cancellation: import('@holochain/client').Record | null;
  status: ExchangeStatus;
  /** The counter-proposal that answers this one, if any (#333). */
  countered_by: ActionHash | null;
  /** An open proposal whose listing or return offer changed since it was made. */
  revised?: boolean;
};

/** The payload of `counter_agreement`: the proposal and the three things a counter may change. */
export type CounterAgreementInput = {
  agreement: ActionHash;
  primary_quantity: ExchangeQuantity | null;
  reciprocal_quantity: ExchangeQuantity | null;
  delivery_timeframe: Timeframe;
};

export type CreateAgreementInput = {
  listing: ActionHash;
  listing_type: ListingType;
  interest: ActionHash;
  primary: ExchangeTerm;
  reciprocal: ExchangeTerm;
  medium: string;
  /** Any revision of one of the listing's mediums; the agreement holds its root (#234). */
  medium_hash: ActionHash;
  /** Under Service Exchange, the giver's chosen offer; null for any other return. */
  reciprocal_offer: ActionHash | null;
  terms: string;
  delivery_timeframe: Timeframe;
};

export type ReviewInput = {
  rating: number;
  on_time: boolean;
  as_agreed: boolean;
  comment: string;
};
