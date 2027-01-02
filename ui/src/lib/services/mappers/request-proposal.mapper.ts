import { Effect as E, pipe } from 'effect';
import { HreaError } from '$lib/errors';
import { HREA_CONTEXTS } from '$lib/errors/error-contexts';
import type { UIRequest } from '$lib/types/ui';
import { measureFor } from '$lib/services/mappers/agreement-commitment.mapper';
import { estimateLabel, hasEstimate } from '$lib/utils/estimate';
import { timeframeLabel } from '$lib/utils/timeframe';
import type { Agent, ResourceSpecification, Proposal, Intent } from '$lib/types/hrea';

/**
 * Request to hREA Proposal + Intents Mapping Infrastructure
 *
 * This module implements the critical business logic for mapping application requests
 * to hREA economic proposals with the two-intent reciprocal pattern:
 *
 * Request → Proposal with:
 * 1. Service Intent: action='work', receiver=requester, resourceSpecifiedBy=serviceType
 * 2. Payment Intent: action='transfer', provider=requester, resourceSpecifiedBy=mediumOfExchange
 *
 * This creates the proper economic reciprocity that hREA requires for value flow modeling.
 */

/**
 * A request's estimate as an hREA intent quantity, or none.
 *
 * hREA's `hasNumericalValue` is a float, so the exact decimal becomes a number only
 * here, in the mirror; the record of truth stays the string. A zero estimate, or one
 * that is not a decimal, gives no quantity: an intent for no hours says nothing.
 * The Unit is the hours Unit the exchange path resolves, by id; hREA rejects a label,
 * and with it the whole proposal. Until that Unit is on the network there is no quantity.
 */
function estimateForHrea(
  hours: string | null | undefined
): { hasNumericalValue: number; hasUnit: string } | undefined {
  // The same rule as the note's (#583): no estimate, no quantity.
  if (!hasEstimate(hours)) return undefined;
  return measureFor(hours, 'hours');
}

export interface RequestProposalMappingParams {
  request: UIRequest;
  requesterAgent: Agent;
  serviceTypeResourceSpecs: ResourceSpecification[];
  mediumOfExchangeResourceSpec: ResourceSpecification;
  /**
   * The medium is a base category (Time Banking, Skill Exchange): it frames the deal, it is
   * not a resource. The reciprocal intent then conforms to nothing, as the design system's
   * hREA page draws it ("none, framed by <medium>"); the medium keeps its specification.
   */
  mediumIsBaseCategory?: boolean;
}

export interface MappedIntent extends Intent {
  isReciprocal: boolean;
}

export interface RequestProposalMappingResult {
  proposal: Proposal;
  serviceIntents: MappedIntent[];
  paymentIntent: MappedIntent;
  allIntents: MappedIntent[];
}

/**
 * Core mapping function that converts a Request to a Proposal + Intents
 * following the two-intent reciprocal pattern.
 *
 * Business Logic:
 * - Creates a single proposal with descriptive name from request
 * - Creates one service intent per service type requested (receiver=requester)
 * - Creates one payment intent for the medium of exchange (provider=requester)
 * - The store creates these intents first, then the proposal that publishes them (proposal-links.ts)
 */
export const createProposalFromRequest = (
  params: RequestProposalMappingParams
): E.Effect<RequestProposalMappingResult, HreaError> =>
  E.gen(function* () {
    const { request, requesterAgent, serviceTypeResourceSpecs, mediumOfExchangeResourceSpec } =
      params;

    // Validate input parameters
    if (!request.title?.trim()) {
      return yield* E.fail(
        HreaError.fromError(
          new Error('Request title is required for proposal creation'),
          HREA_CONTEXTS.MAP_TO_HREA
        )
      );
    }

    if (serviceTypeResourceSpecs.length === 0) {
      return yield* E.fail(
        HreaError.fromError(
          new Error('At least one service type resource specification is required'),
          HREA_CONTEXTS.MAP_TO_HREA
        )
      );
    }

    // Create proposal with descriptive name and note
    const proposalName = `Request: ${request.title}`;
    const proposalNote = createProposalNote(request, requesterAgent);

    const proposal: Proposal = {
      id: '', // Will be set by hREA service
      name: proposalName,
      note: proposalNote,
      eligible: [requesterAgent.id], // Requester is eligible for this proposal
      created: new Date().toISOString()
    };

    // Create service intents (one per service type requested) — primary intents, not reciprocal
    const serviceIntents: MappedIntent[] = serviceTypeResourceSpecs.map((resourceSpec) => ({
      id: '', // Will be set by hREA service
      action: 'work', // Service provision action
      receiver: requesterAgent.id, // Requester receives the service
      resourceSpecifiedBy: resourceSpec.id,
      resourceQuantity: estimateForHrea(request.time_estimate_hours),
      isReciprocal: false
    }));

    // Create payment intent (requester provides payment) — reciprocal intent
    const paymentIntent: MappedIntent = {
      id: '', // Will be set by hREA service
      action: 'transfer', // Payment/transfer action
      provider: requesterAgent.id, // Requester provides the payment
      resourceSpecifiedBy: params.mediumIsBaseCategory
        ? undefined
        : mediumOfExchangeResourceSpec.id,
      isReciprocal: true
    };

    // Combine all intents
    const allIntents: MappedIntent[] = [...serviceIntents, paymentIntent];

    return {
      proposal,
      serviceIntents,
      paymentIntent,
      allIntents
    };
  });

/**
 * Creates a comprehensive proposal note from request details
 */
function createProposalNote(request: UIRequest, requesterAgent: Agent): string {
  const lines: string[] = [];

  // Basic request information
  lines.push(`Description: ${request.description}`);
  lines.push(`Requested by: ${requesterAgent.name} (${requesterAgent.id})`);

  // Time and scheduling information
  // The listing's estimate, printed as written (#525). Zero hours is no estimate (F19,
  // #578), so the note leaves it out, as the intent carries no quantity for it (#583).
  if (hasEstimate(request.time_estimate_hours)) {
    lines.push(`Estimated time: ${estimateLabel(request.time_estimate_hours)}`);
  }

  if (request.time_preference) {
    lines.push(`Time preference: ${request.time_preference}`);
  }

  if (request.time_zone) {
    lines.push(`Time zone: ${request.time_zone}`);
  }

  if (request.timeframe) {
    lines.push(`Timeframe: ${timeframeLabel(request.timeframe)}`);
  }

  // Contact and interaction preferences
  if (request.contact_preference) {
    lines.push(`Contact preference: ${request.contact_preference}`);
  }

  if (request.interaction_type) {
    lines.push(`Interaction type: ${request.interaction_type}`);
  }

  // Additional links and resources
  if (request.links && request.links.length > 0) {
    lines.push(`Links: ${request.links.join(', ')}`);
  }

  // hREA mapping metadata
  lines.push('');
  lines.push('--- hREA Mapping ---');
  lines.push(`Original request hash: ${request.original_action_hash || 'N/A'}`);
  lines.push(`Created: ${new Date().toISOString()}`);

  return lines.join('\n');
}

/**
 * Helper function to validate that required hREA entities exist for mapping
 */
export const validateRequestMappingRequirements = (
  request: UIRequest,
  requesterAgent: Agent | null,
  serviceTypeResourceSpecs: ResourceSpecification[],
  mediumOfExchangeResourceSpec: ResourceSpecification | null
): E.Effect<void, HreaError> =>
  E.gen(function* () {
    const errors: string[] = [];

    if (!requesterAgent) {
      errors.push('Requester agent not found in hREA');
    }

    if (!request.service_type_hash) {
      errors.push('Request must name a service type');
    }

    if (serviceTypeResourceSpecs.length === 0) {
      errors.push('No service type resource specifications found in hREA');
    }

    if (!request.medium_of_exchange_hashes || request.medium_of_exchange_hashes.length === 0) {
      errors.push('Request must have a medium of exchange');
    }

    if (!mediumOfExchangeResourceSpec) {
      errors.push('Medium of exchange resource specification not found in hREA');
    }

    if (errors.length > 0) {
      return yield* E.fail(
        HreaError.fromError(
          new Error(`Request mapping validation failed: ${errors.join('; ')}`),
          HREA_CONTEXTS.MAP_TO_HREA
        )
      );
    }
  });

/**
 * Creates action hash reference for storing proposal ID in request
 */
export const createProposalReference = (proposalId: string): string => {
  return `ref:proposal:${proposalId}`;
};

/**
 * Extracts proposal ID from action hash reference
 */
export const extractProposalIdFromReference = (reference: string): string | null => {
  const match = reference.match(/^ref:proposal:(.+)$/);
  return match ? match[1] : null;
};
