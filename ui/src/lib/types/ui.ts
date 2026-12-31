import type { ActionHash, AgentPubKey } from '@holochain/client';
import type {
  UserInDHT,
  StatusInDHT,
  OrganizationInDHT,
  RequestInDHT,
  OfferInDHT,
  ServiceTypeInDHT
} from './holochain';
import type * as Effect from 'effect/Effect';
import type { SvelteComponentType } from './component';
import type { Schema as S } from 'effect';

export enum OrganizationRole {
  Member = 'member',
  Coordinator = 'coordinator'
}

export type UIStatus = StatusInDHT & {
  duration?: number;
  original_action_hash: ActionHash;
  previous_action_hash: ActionHash;
  created_at?: number;
  updated_at?: number;
};

export type Revision = {
  status: UIStatus;
  timestamp: number;
  entity: UIUser | UIOrganization;
};

export type UIUser = UserInDHT & {
  agents?: AgentPubKey[];
  remaining_time?: number;
  original_action_hash: ActionHash;
  previous_action_hash: ActionHash;
  status?: UIStatus;
  status_history?: Revision[];
  organizations?: ActionHash[];
  /** Set by createUIUser from the record's timestamp, in milliseconds. */
  created_at?: number;
  /** When the profile's latest revision was written, in milliseconds (#331). */
  updated_at?: number;
  role?: OrganizationRole;
  // Test mode peer fields
  is_test_peer?: boolean;
  // Identity source tracking
  identitySource?: 'moss' | 'standalone';
};

export type UIOrganization = OrganizationInDHT & {
  members: ActionHash[];
  coordinators: ActionHash[];
  contact?: { user_hash: ActionHash; role: string };
  status?: UIStatus;
  original_action_hash: ActionHash;
  previous_action_hash: ActionHash;
};

export type UIRequest = RequestInDHT & {
  original_action_hash: ActionHash;
  previous_action_hash: ActionHash;
  creator?: ActionHash;
  organization?: ActionHash;
  created_at?: number;
  updated_at?: number;
  /** Optional here because it arrives from a links fetch, not the entry. */
  service_type_hash?: ActionHash;
  medium_of_exchange_hashes?: ActionHash[];
  /** The poster's key, set only when the record read is the original (#692). */
  authorPubKey?: Uint8Array; // For permission checking fallback
  /** Who wrote the revision read: the poster, or a coordinator or moderator (#692). */
  lastChangedBy?: Uint8Array;
  /**
   * Whether the listing's service types and mediums were actually read.
   *
   * **`undefined` means nobody has looked yet**, which is not the same as none. Both
   * hash arrays default to `[]`, so a listing built from a bare record, or served from
   * cache before its links were fetched, is indistinguishable from one that genuinely
   * names no service. The detail pages read the empty array and said "No service types
   * specified", then filled in moments later.
   *
   * `'failed'` is the third state. A link read that fails is caught and turned into `[]`
   * on this path, so without this a failure also reads as none.
   */
  terms_load?: 'ok' | 'failed';
};

export type UIOffer = OfferInDHT & {
  original_action_hash: ActionHash;
  previous_action_hash: ActionHash;
  creator?: ActionHash;
  organization?: ActionHash;
  created_at?: number;
  updated_at?: number;
  /** Optional here because it arrives from a links fetch, not the entry. */
  service_type_hash?: ActionHash;
  medium_of_exchange_hashes?: ActionHash[];
  /** The poster's key, set only when the record read is the original (#692). */
  authorPubKey?: Uint8Array;
  /** Who wrote the revision read: the poster, or a coordinator or moderator (#692). */
  lastChangedBy?: Uint8Array;
  /**
   * Whether the listing's service types and mediums were actually read.
   *
   * **`undefined` means nobody has looked yet**, which is not the same as none. Both
   * hash arrays default to `[]`, so a listing built from a bare record, or served from
   * cache before its links were fetched, is indistinguishable from one that genuinely
   * names no service. The detail pages read the empty array and said "No service types
   * specified", then filled in moments later.
   *
   * `'failed'` is the third state. A link read that fails is caught and turned into `[]`
   * on this path, so without this a failure also reads as none.
   */
  terms_load?: 'ok' | 'failed';
};

export type UIServiceType = ServiceTypeInDHT & {
  original_action_hash: ActionHash;
  previous_action_hash: ActionHash;
  creator?: ActionHash;
  created_at?: number;
  updated_at?: number;
  status: 'pending' | 'approved' | 'rejected';
};

// ============================================================================
// EXCHANGES
// ============================================================================

type Timed = { created_at: number };

export type UIInterest = import('$lib/types/holochain').InterestInDHT &
  Timed & {
    interest_hash: ActionHash;
  };

/** An exchange read by role; who did what is answered by the zome. */
export type UIExchange = Timed & {
  agreement_hash: ActionHash;
  agreement: import('$lib/types/holochain').AgreementInDHT;
  status: import('$lib/types/holochain').ExchangeStatus;
  response?: import('$lib/types/holochain').ResponseInDHT & Timed;
  provider_done?: Timed;
  receiver_done?: Timed;
  provider_review?: import('$lib/types/holochain').ReviewInDHT & Timed;
  receiver_review?: import('$lib/types/holochain').ReviewInDHT & Timed;
  cancellation?: import('$lib/types/holochain').CancellationInDHT & Timed;
  /** The counter-proposal that answers this one: the next round (#333). */
  countered_by?: ActionHash;
  /**
   * An open proposal whose listing, or service return's offer, changed after it was made:
   * it can be declined, not accepted or countered, as the terms need agreeing again.
   */
  revised?: boolean;
};

// ============================================================================
// MODAL TYPES
// ============================================================================

export type AlertModalMeta = {
  id: string;
  message: string;
  confirmLabel?: string;
  /** Where the button goes after closing the pop-up. Without it, the button only closes it. */
  confirmHref?: string;
};

export type ConfirmModalMeta = {
  id: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
};

export type PromptModalMeta = {
  id: string;
  message: string;
  inputs: {
    label: string;
    type: 'text' | 'number' | 'password';
    name: string;
    placeholder?: string;
    value?: string;
    required?: boolean;
    min?: number;
    max?: number;
  }[];
  confirmText?: string;
};

// Composable-related UI types
// Standard composable options interface
export interface UseComposableOptions<TState = object> {
  initialState?: Partial<TState>;
  onStateChange?: (state: TState) => void;
  dependencies?: Record<string, unknown>;
}

// Standard composable return interface
export interface UseComposableReturn<TState, TActions> {
  // State (always derived for reactivity)
  state: TState;

  // Computed/derived values
  computed?: Record<string, unknown>;

  // Actions (Effect-based functions)
  actions: TActions;

  // Cleanup function
  cleanup?: () => void;
}

// Base state interface that all composables should extend
export interface BaseComposableState {
  isLoading: boolean;
  error: string | null;
}

// Management composable options
export interface UseManagementOptions<TEntity> {
  autoLoad?: boolean;
  cacheEnabled?: boolean;
  onEntityChange?: (entities: TEntity[]) => void;
  initialState?: Partial<BaseComposableState>;
  onStateChange?: (state: BaseComposableState) => void;
}

// Management composable actions
export interface UseManagementActions<TEntity, TInput> {
  load: () => Promise<void>;
  create: (input: TInput) => Promise<TEntity>;
  update: (id: string, input: Partial<TInput>) => Promise<TEntity>;
  delete: (id: string) => Promise<void>;
  refresh: () => Promise<void>;
}

// Search composable options
export interface UseSearchOptions<TEntity> {
  debounceMs?: number;
  minSearchLength?: number;
  urlParamSync?: boolean;
  onResultsChange?: (results: TEntity[]) => void;
  tagCloudBehavior?: 'toggle' | 'add-only';
  initialState?: Partial<SearchComposableState>;
  onStateChange?: (state: SearchComposableState) => void;
}

// Search composable state
export interface SearchComposableState extends BaseComposableState {
  searchTerm: string;
  selectedFilterTags: string[];
  tagFilterMode: 'any' | 'all';
  showAdvancedSearch: boolean;
}

// Search composable actions
export interface UseSearchActions<TEntity> {
  search: (term: string) => void;
  filter: (filters: Record<string, unknown>) => void;
  clearSearch: () => void;
  clearFilters: () => void;
  clearAll: () => void;
  filterEntities: (entities: TEntity[]) => TEntity[];
  handleTagFilterChange: (tags: string[]) => void;
  toggleAdvancedSearch: () => void;
  handleTagCloudClick: (tag: string) => void;
}

// Modal composable options
export interface UseModalOptions {
  autoFocus?: boolean;
  closeOnEscape?: boolean;
  closeOnOutsideClick?: boolean;
}

// Modal composable actions
export interface UseModalActions {
  open: (component: SvelteComponentType, props?: Record<string, unknown>) => Promise<unknown>;
  close: (result?: unknown) => void;
  confirm: (message: string, options?: ConfirmOptions) => Promise<boolean>;
}

// Confirm modal options
export interface ConfirmOptions {
  confirmLabel?: string;
  cancelLabel?: string;
  variant?: 'danger' | 'warning' | 'info';
}

// ============================================================================
// Toast Composable Types
// ============================================================================

export interface UseToastActions {
  show: (message: string, type?: 'success' | 'error' | 'warning' | 'info') => void;
  success: (message: string) => void;
  error: (message: string) => void;
  warning: (message: string) => void;
  info: (message: string) => void;
}

// Utility types for common patterns
export type ComposableCleanupFunction = () => void;
export type ComposableStateUpdater = (updater: () => void) => void;

// =================================================================
// Form Validation Composable
// =================================================================

export type FormErrors<T> = Partial<Record<keyof T, string>>;

export type FormState<T extends object> = {
  values: T;
  errors: FormErrors<T>;
  touched: Partial<Record<keyof T, boolean>>;
};

export type FormActions<T extends object> = {
  updateField: <K extends keyof T>(field: K, value: T[K]) => void;
  setTouched: (field: keyof T, isTouched: boolean) => void;
  validateField: (field: keyof T) => Promise<boolean>;
  validateForm: () => Effect.Effect<
    T,
    { _tag: 'ValidationError'; errors: FormErrors<T> } | { _tag: 'UnknownError'; error: unknown }
  >;
  reset: () => void;
};

export type UseFormValidation<T extends object> = {
  isValid: boolean;
  isDirty: boolean;
} & FormState<T> &
  FormActions<T>;

export interface UseFormValidationOptions<T extends object> {
  schema: S.Schema<T>;
  initialValues: T;
}
