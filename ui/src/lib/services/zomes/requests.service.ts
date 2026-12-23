import type { ActionHash, Record } from '@holochain/client';
import { HolochainClientServiceTag } from '$lib/services/HolochainClientService.svelte';
import { Effect as E, Layer, Context } from 'effect';
import { RequestError } from '$lib/errors/requests.errors';
import { REQUEST_CONTEXTS } from '$lib/errors/error-contexts';
import { RequestInDHT, RequestInput } from '$lib/schemas/requests.schemas';
import { wrapZomeCallWithErrorFactory } from '$lib/utils/zome-helpers';

// Re-export RequestError for external use
export { RequestError };

// Re-export types for external use
export type { RequestInDHT, RequestInput };

// --- Service Interface ---

export interface RequestsService {
  readonly createRequest: (
    request: RequestInput,
    organizationHash?: ActionHash
  ) => E.Effect<Record, RequestError>;
  readonly getLatestRequestRecord: (
    originalActionHash: ActionHash
  ) => E.Effect<Record | null, RequestError>;
  /** The record one action hash names, any revision; null once the request is deleted. */
  readonly getRequestRecord: (actionHash: ActionHash) => E.Effect<Record | null, RequestError>;
  readonly getLatestRequest: (
    originalActionHash: ActionHash
  ) => E.Effect<RequestInDHT | null, RequestError>;
  readonly updateRequest: (
    originalActionHash: ActionHash,
    previousActionHash: ActionHash,
    updatedRequest: RequestInput
  ) => E.Effect<Record, RequestError>;
  readonly getActiveRequestsRecords: () => E.Effect<Record[], RequestError>;
  readonly getArchivedRequestsRecords: () => E.Effect<Record[], RequestError>;
  readonly getUserRequestsRecords: (userHash: ActionHash) => E.Effect<Record[], RequestError>;
  readonly getUserActiveRequestsRecords: (userHash: ActionHash) => E.Effect<Record[], RequestError>;
  readonly getUserArchivedRequestsRecords: (
    userHash: ActionHash
  ) => E.Effect<Record[], RequestError>;
  /** A member's own removed requests, for their My Listings (ruling 51). */
  readonly getUserRemovedRequestsRecords: (
    userHash: ActionHash
  ) => E.Effect<Record[], RequestError>;
  readonly getOrganizationRequestsRecords: (
    organizationHash: ActionHash
  ) => E.Effect<Record[], RequestError>;
  /**
   * Removes a request: hidden from every public list, kept for its creator, nothing
   * erased (ruling 51). `reason` is required when someone other than the creator removes it.
   */
  readonly removeRequest: (
    requestHash: ActionHash,
    reason?: string | null
  ) => E.Effect<Record, RequestError>;
  /** Restores a removed request to active, with the same reason rule. */
  readonly restoreRequest: (
    requestHash: ActionHash,
    reason?: string | null
  ) => E.Effect<Record, RequestError>;
  readonly archiveRequest: (requestHash: ActionHash) => E.Effect<boolean, RequestError>;
  readonly getMyListings: (userHash: ActionHash) => E.Effect<Record[], RequestError>;
  readonly getRequestsByTag: (tag: string) => E.Effect<Record[], RequestError>;
  readonly getServiceTypesForRequest: (
    requestHash: ActionHash
  ) => E.Effect<ActionHash[], RequestError>;
  readonly getMediumsOfExchangeForRequest: (
    requestHash: ActionHash
  ) => E.Effect<ActionHash[], RequestError>;
  readonly getRequestOrganization: (
    requestHash: ActionHash
  ) => E.Effect<ActionHash | null, RequestError>;
  /** The poster's User record, read from the chain root's creator link (#692). */
  readonly getRequestCreator: (
    requestHash: ActionHash
  ) => E.Effect<ActionHash | null, RequestError>;
}

export class RequestsServiceTag extends Context.Tag('RequestsService')<
  RequestsServiceTag,
  RequestsService
>() {}

export const RequestsServiceLive: Layer.Layer<
  RequestsServiceTag,
  never,
  HolochainClientServiceTag
> = Layer.effect(
  RequestsServiceTag,
  E.gen(function* () {
    const holochainClient = yield* HolochainClientServiceTag;

    // Simple wrapper for Promise-based zome calls
    const wrapZomeCall = <T>(
      zomeName: string,
      fnName: string,
      payload: unknown,
      context: string = REQUEST_CONTEXTS.CREATE_REQUEST
    ): E.Effect<T, RequestError> =>
      wrapZomeCallWithErrorFactory(
        holochainClient,
        zomeName,
        fnName,
        payload,
        context,
        RequestError.fromError
      );

    const createRequest = (
      request: RequestInput,
      organizationHash?: ActionHash
    ): E.Effect<Record, RequestError> =>
      wrapZomeCall('requests', 'create_request', {
        request: {
          title: request.title,
          description: request.description,
          contact_preference: request.contact_preference,
          // #380: carried as given, so an edit never drops them.
          timeframe: request.timeframe ?? null,
          time_estimate_hours: request.time_estimate_hours ?? null,
          amount: request.amount ?? null,
          time_preference: request.time_preference,
          time_zone: request.time_zone,
          interaction_type: request.interaction_type,
          links: request.links,
          status: 'Active' // Default status for new requests
        },
        organization: organizationHash,
        service_type_hash: request.service_type_hash,
        medium_of_exchange_hashes: request.medium_of_exchange_hashes || []
      });

    const getLatestRequestRecord = (
      originalActionHash: ActionHash
    ): E.Effect<Record | null, RequestError> =>
      wrapZomeCall('requests', 'get_latest_request_record', originalActionHash);

    const getRequestRecord = (actionHash: ActionHash): E.Effect<Record | null, RequestError> =>
      wrapZomeCall('requests', 'get_request', actionHash);

    const getLatestRequest = (
      originalActionHash: ActionHash
    ): E.Effect<RequestInDHT | null, RequestError> =>
      wrapZomeCall('requests', 'get_latest_request', originalActionHash);

    const updateRequest = (
      originalActionHash: ActionHash,
      previousActionHash: ActionHash,
      updated_request: RequestInput
    ): E.Effect<Record, RequestError> =>
      wrapZomeCall('requests', 'update_request', {
        original_action_hash: originalActionHash,
        previous_action_hash: previousActionHash,
        updated_request: {
          title: updated_request.title,
          description: updated_request.description,
          contact_preference: updated_request.contact_preference,
          // #380: carried as given, so an edit never drops them.
          timeframe: updated_request.timeframe ?? null,
          time_estimate_hours: updated_request.time_estimate_hours ?? null,
          amount: updated_request.amount ?? null,
          time_preference: updated_request.time_preference,
          time_zone: updated_request.time_zone,
          interaction_type: updated_request.interaction_type,
          links: updated_request.links,
          status: 'Active' // Default status for updated requests
        },
        service_type_hash: updated_request.service_type_hash,
        medium_of_exchange_hashes: updated_request.medium_of_exchange_hashes || []
      });

    const getActiveRequestsRecords = (): E.Effect<Record[], RequestError> =>
      wrapZomeCall('requests', 'get_active_requests', null);

    const getArchivedRequestsRecords = (): E.Effect<Record[], RequestError> =>
      wrapZomeCall('requests', 'get_archived_requests', null);

    const getUserRequestsRecords = (userHash: ActionHash): E.Effect<Record[], RequestError> =>
      wrapZomeCall('requests', 'get_user_requests', userHash);

    const getUserActiveRequestsRecords = (userHash: ActionHash): E.Effect<Record[], RequestError> =>
      wrapZomeCall('requests', 'get_user_active_requests', userHash);

    const getUserArchivedRequestsRecords = (
      userHash: ActionHash
    ): E.Effect<Record[], RequestError> =>
      wrapZomeCall('requests', 'get_user_archived_requests', userHash);

    const getUserRemovedRequestsRecords = (
      userHash: ActionHash
    ): E.Effect<Record[], RequestError> =>
      wrapZomeCall('requests', 'get_user_removed_requests', userHash);

    const getOrganizationRequestsRecords = (
      organizationHash: ActionHash
    ): E.Effect<Record[], RequestError> =>
      wrapZomeCall('requests', 'get_organization_requests', organizationHash);

    const removeRequest = (
      requestHash: ActionHash,
      reason?: string | null
    ): E.Effect<Record, RequestError> =>
      wrapZomeCall('requests', 'remove_request', {
        original_action_hash: requestHash,
        reason: reason ?? null
      });

    const restoreRequest = (
      requestHash: ActionHash,
      reason?: string | null
    ): E.Effect<Record, RequestError> =>
      wrapZomeCall('requests', 'restore_request', {
        original_action_hash: requestHash,
        reason: reason ?? null
      });

    const archiveRequest = (requestHash: ActionHash): E.Effect<boolean, RequestError> =>
      wrapZomeCall('requests', 'archive_request', requestHash);

    const getMyListings = (userHash: ActionHash): E.Effect<Record[], RequestError> =>
      wrapZomeCall('requests', 'get_my_listings', userHash);

    const getRequestsByTag = (tag: string): E.Effect<Record[], RequestError> =>
      wrapZomeCall('requests', 'get_requests_by_tag', tag);

    const getServiceTypesForRequest = (
      requestHash: ActionHash
    ): E.Effect<ActionHash[], RequestError> =>
      wrapZomeCall('service_types', 'get_service_types_for_entity', {
        original_action_hash: requestHash,
        entity: 'request'
      });

    const getMediumsOfExchangeForRequest = (
      requestHash: ActionHash
    ): E.Effect<ActionHash[], RequestError> =>
      wrapZomeCall('mediums_of_exchange', 'get_mediums_of_exchange_for_entity', {
        original_action_hash: requestHash,
        entity: 'request'
      });

    const getRequestOrganization = (
      requestHash: ActionHash
    ): E.Effect<ActionHash | null, RequestError> =>
      wrapZomeCall('requests', 'get_request_organization', requestHash);

    const getRequestCreator = (
      requestHash: ActionHash
    ): E.Effect<ActionHash | null, RequestError> =>
      wrapZomeCall('requests', 'get_request_creator', requestHash);

    return RequestsServiceTag.of({
      createRequest,
      getLatestRequestRecord,
      getRequestRecord,
      getLatestRequest,
      updateRequest,
      getActiveRequestsRecords,
      getArchivedRequestsRecords,
      getUserRequestsRecords,
      getUserActiveRequestsRecords,
      getUserArchivedRequestsRecords,
      getUserRemovedRequestsRecords,
      getOrganizationRequestsRecords,
      removeRequest,
      restoreRequest,
      archiveRequest,
      getMyListings,
      getRequestsByTag,
      getServiceTypesForRequest,
      getMediumsOfExchangeForRequest,
      getRequestOrganization,
      getRequestCreator
    });
  })
);
