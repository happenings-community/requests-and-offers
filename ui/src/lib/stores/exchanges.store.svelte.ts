import type { ActionHash, Record } from '@holochain/client';
import { Effect as E, pipe } from 'effect';
import {
  ExchangesServiceTag,
  ExchangesServiceLive,
  type ExchangesService
} from '$lib/services/zomes/exchanges.service';
import { HolochainClientServiceLive } from '$lib/services/HolochainClientService.svelte';
import { ExchangeError } from '$lib/errors/exchanges.errors';
import { decodeRecord } from '$lib/utils';
import { withLoadingState } from '$lib/utils/store-helpers';
import type { LoadingStateSetter } from '$lib/types/store-helpers';
import type {
  AgreementInDHT,
  CancellationInDHT,
  CounterAgreementInput,
  CreateAgreementInput,
  ExchangeReadModel,
  InterestInDHT,
  ListingType,
  ResponseInDHT,
  ReviewInDHT,
  ReviewInput
} from '$lib/types/holochain';
import type { UIExchange, UIInterest } from '$lib/types/ui';
import { storeEventBus } from '$lib/stores/storeEvents';


// ============================================================================
// TYPES
// ============================================================================

export type ExchangesStore = {
  readonly exchanges: UIExchange[];
  readonly loading: boolean;
  readonly error: string | null;

  loadMyExchanges: () => E.Effect<UIExchange[], ExchangeError>;
  refreshMyExchanges: () => E.Effect<UIExchange[], ExchangeError>;
  getExchange: (agreement: ActionHash) => E.Effect<UIExchange, ExchangeError>;
  getExchangesForListing: (listing: ActionHash) => E.Effect<UIExchange[], ExchangeError>;
  getInterestsForListing: (listing: ActionHash) => E.Effect<UIInterest[], ExchangeError>;
  getMyInterests: () => E.Effect<UIInterest[], ExchangeError>;
  createInterest: (listing: ActionHash, listingType: ListingType) => E.Effect<UIInterest, ExchangeError>;
  withdrawInterest: (interest: ActionHash) => E.Effect<void, ExchangeError>;
  createAgreement: (input: CreateAgreementInput) => E.Effect<UIExchange, ExchangeError>;
  respond: (agreement: ActionHash, accepted: boolean, note: string) => E.Effect<UIExchange, ExchangeError>;
  /** Sends a counter-proposal and declines the original in one commit; returns the counter (#333). */
  counter: (input: CounterAgreementInput) => E.Effect<UIExchange, ExchangeError>;
  complete: (agreement: ActionHash) => E.Effect<UIExchange, ExchangeError>;
  review: (agreement: ActionHash, review: ReviewInput) => E.Effect<UIExchange, ExchangeError>;
  cancel: (agreement: ActionHash, note: string) => E.Effect<UIExchange, ExchangeError>;
};

// ============================================================================
// DECODING
// ============================================================================

const timed = (record: Record) => ({
  created_at: Math.floor(Number(record.signed_action.hashed.content.header.timestamp) / 1000)
});

const hashOf = (record: Record): ActionHash => record.signed_action.hashed.hash;

const entryWithTime = <T>(record: Record | null): (T & { created_at: number }) | undefined =>
  record ? { ...decodeRecord<T>(record), ...timed(record) } : undefined;

const toUIInterest = (record: Record): UIInterest => ({
  ...decodeRecord<InterestInDHT>(record),
  ...timed(record),
  interest_hash: hashOf(record)
});

const toUIExchange = (model: ExchangeReadModel): UIExchange => ({
  ...timed(model.agreement),
  agreement_hash: hashOf(model.agreement),
  agreement: decodeRecord<AgreementInDHT>(model.agreement),
  status: model.status,
  response: entryWithTime<ResponseInDHT>(model.response),
  provider_done: model.provider_completion ? timed(model.provider_completion) : undefined,
  receiver_done: model.receiver_completion ? timed(model.receiver_completion) : undefined,
  provider_review: entryWithTime<ReviewInDHT>(model.provider_review),
  receiver_review: entryWithTime<ReviewInDHT>(model.receiver_review),
  cancellation: entryWithTime<CancellationInDHT>(model.cancellation),
  countered_by: model.countered_by ?? undefined,
  revised: model.revised ?? false
});

// ============================================================================
// STORE
//
// No cache. Every read model here is mutable by the counterparty from another
// agent, and the whole surface turns on whose move it is, so a TTL cache would
// serve a stale turn and tell a member the exchange is waiting on someone it is
// not. The reads are a single zome call each; correctness is worth more than
// the round trip. Revisit when signals replace the poll (#51, #213).
// ============================================================================

export const createExchangesStore = (): E.Effect<ExchangesStore, never, ExchangesServiceTag> =>
  E.gen(function* () {
    const service: ExchangesService = yield* ExchangesServiceTag;

    let exchanges = $state<UIExchange[]>([]);
    let loading = $state(false);
    let error = $state<string | null>(null);

    const setters: LoadingStateSetter = {
      setLoading: (value) => {
        loading = value;
      },
      setError: (value) => {
        error = value;
      }
    };

    /** Runs an effect with the store's loading and error flags around it. */
    const tracked = <A>(effect: E.Effect<A, ExchangeError>): E.Effect<A, ExchangeError> =>
      withLoadingState(() => effect)(setters);

    /** Replaces an exchange in the list by agreement hash, or appends it. */
    const upsert = (exchange: UIExchange) => {
      const key = exchange.agreement_hash.toString();
      const i = exchanges.findIndex((x) => x.agreement_hash.toString() === key);
      if (i >= 0) exchanges[i] = exchange;
      else exchanges.push(exchange);
      return exchange;
    };

    const refetch = (agreement: ActionHash) =>
      pipe(service.getExchange(agreement), E.map(toUIExchange), E.map(upsert));

    const fetchMyExchanges = () =>
      pipe(
        service.getMyExchanges(),
        E.map((models) => models.map(toUIExchange)),
        E.map((list) => {
          exchanges = list;
          return list;
        }),
        // The hREA store repairs any accepted exchange whose mirror never landed.
        E.tap((list) => E.sync(() => storeEventBus.emit('exchanges:loaded', { exchanges: list })))
      );

    const loadMyExchanges = () => tracked(fetchMyExchanges());

    // Same fetch without the loading flag, for background polling.
    const refreshMyExchanges = () => fetchMyExchanges();

    const getExchange = (agreement: ActionHash) => tracked(refetch(agreement));

    const getExchangesForListing = (listing: ActionHash) =>
      tracked(pipe(service.getExchangesForListing(listing), E.map((m) => m.map(toUIExchange))));

    const getInterestsForListing = (listing: ActionHash) =>
      tracked(pipe(service.getInterestsForListing(listing), E.map((r) => r.map(toUIInterest))));

    const getMyInterests = () =>
      tracked(pipe(service.getMyInterests(), E.map((r) => r.map(toUIInterest))));

    const createInterest = (listing: ActionHash, listingType: ListingType) =>
      tracked(pipe(service.createInterest(listing, listingType), E.map(toUIInterest)));

    const withdrawInterest = (interest: ActionHash) =>
      tracked(pipe(service.withdrawInterest(interest), E.asVoid));

    const createAgreement = (input: CreateAgreementInput) =>
      tracked(
        pipe(
          service.createAgreement(input),
          E.flatMap((record) => refetch(hashOf(record)))
        )
      );

    /** The original is re-read too, so the list shows it declined and pointing forward. */
    const counter = (input: CounterAgreementInput) =>
      tracked(
        pipe(
          service.counterAgreement(input),
          E.flatMap((record) => refetch(hashOf(record))),
          E.tap(() => refetch(input.agreement))
        )
      );

    const afterWrite = (agreement: ActionHash, write: E.Effect<Record, ExchangeError>) =>
      tracked(pipe(write, E.flatMap(() => refetch(agreement))));

    const respond = (agreement: ActionHash, accepted: boolean, note: string) =>
      pipe(
        afterWrite(agreement, service.respondToAgreement(agreement, accepted, note)),
        E.tap((exchange) =>
          E.sync(() => {
            if (accepted) storeEventBus.emit('exchange:accepted', { exchange });
          })
        )
      );

    const complete = (agreement: ActionHash) =>
      pipe(
        afterWrite(agreement, service.completeAgreement(agreement)),
        E.tap((exchange) => E.sync(() => storeEventBus.emit('exchange:completed', { exchange })))
      );

    const review = (agreement: ActionHash, input: ReviewInput) =>
      afterWrite(agreement, service.reviewAgreement(agreement, input));

    const cancel = (agreement: ActionHash, note: string) =>
      pipe(
        afterWrite(agreement, service.cancelAgreement(agreement, note)),
        E.tap((exchange) => E.sync(() => storeEventBus.emit('exchange:cancelled', { exchange })))
      );

    return {
      get exchanges() {
        return exchanges;
      },
      get loading() {
        return loading;
      },
      get error() {
        return error;
      },
      loadMyExchanges,
      refreshMyExchanges,
      getExchange,
      getExchangesForListing,
      getInterestsForListing,
      getMyInterests,
      createInterest,
      withdrawInterest,
      createAgreement,
      respond,
      counter,
      complete,
      review,
      cancel
    };
  });

// ============================================================================
// STORE INSTANCE
// ============================================================================

const exchangesStore: ExchangesStore = pipe(
  createExchangesStore(),
  E.provide(ExchangesServiceLive),
  E.provide(HolochainClientServiceLive),
  E.runSync
);

export default exchangesStore;
