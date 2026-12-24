import { describe, it, expect, vi, beforeEach } from 'vitest';
import { Effect as E } from 'effect';
import { encode } from '@msgpack/msgpack';
import { AdministrationEntity } from '$lib/types/holochain';

/**
 * **The order the stores are imported in changes nothing** (Phase 1 gate, PR 1.6).
 *
 * Each store builds its singleton at module scope with `E.runSync`. While two stores imported
 * each other, the one evaluated second saw the other's binding unset until evaluation
 * finished, and which one that was depended on the bundler's entry order. Users no longer
 * imports administration, so importing administration first, then users, and the reverse,
 * must give the same stores and the same answers.
 *
 * Every case starts from a fresh module graph and answers zome calls from one stand-in, so
 * the two orders differ only in the order of the two imports.
 */

const userHash = new Uint8Array(39).fill(7);

const record = (entry: unknown, fill: number) => ({
  signed_action: {
    hashed: {
      hash: new Uint8Array(39).fill(fill),
      content: { header: { timestamp: 1_700_000_000_000_000 }, data: { type: 'Create' } }
    }
  },
  entry: { Present: { entry: encode(entry) } }
});

const answers: Record<string, unknown> = {
  get_latest_user_record: record(
    { name: 'Pat Member', nickname: 'pat', user_type: 'advocate', email: 'p@e.org' },
    1
  ),
  get_latest_status_record_for_entity: record(
    { status_type: 'accepted', reason: null, suspended_until: null },
    2
  )
};

type Order = 'administration first' | 'users first';

/** A fresh module graph transforms every store again: slower than a unit test's default 5 s. */
const FRESH_GRAPH_TIMEOUT = 30_000;

/** Imports both stores in `order` on a fresh graph, and reads one member through each. */
async function observe(order: Order) {
  vi.resetModules();
  const hc = (await import('$lib/services/HolochainClientService.svelte')).default;
  vi.spyOn(hc, 'waitForConnection').mockResolvedValue(undefined as never);
  const callZome = vi
    .spyOn(hc, 'callZome')
    .mockImplementation(async (_zome: string, fnName: string) => answers[fnName] ?? null);

  const paths = {
    administration: '$lib/stores/administration.store.svelte',
    users: '$lib/stores/users.store.svelte'
  } as const;
  const sequence =
    order === 'administration first'
      ? (['administration', 'users'] as const)
      : (['users', 'administration'] as const);

  const loaded: Record<string, unknown> = {};
  for (const name of sequence) loaded[name] = (await import(paths[name])).default;
  const administrationStore = loaded.administration as {
    getLatestStatusForEntity: (
      hash: Uint8Array,
      entity: AdministrationEntity
    ) => E.Effect<unknown, unknown>;
  };
  const usersStore = loaded.users as {
    getLatestUser: (hash: Uint8Array) => E.Effect<unknown, unknown>;
  };

  const status = await E.runPromise(
    administrationStore.getLatestStatusForEntity(userHash, AdministrationEntity.Users)
  );
  const user = await E.runPromise(usersStore.getLatestUser(userHash));

  return {
    defined: { administration: loaded.administration !== undefined, users: !!loaded.users },
    administrationKeys: Object.keys(loaded.administration as object).sort(),
    usersKeys: Object.keys(loaded.users as object).sort(),
    status,
    user,
    zomeCalls: callZome.mock.calls.map(([zome, fnName]) => `${zome}.${fnName}`)
  };
}

describe('store import order: administration and users', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  it(
    'both stores are defined, in either order',
    async () => {
      for (const order of ['administration first', 'users first'] as const) {
        const seen = await observe(order);
        expect(seen.defined, order).toEqual({ administration: true, users: true });
      }
    },
    FRESH_GRAPH_TIMEOUT
  );

  it(
    'importing administration then users, and the reverse, behave identically',
    async () => {
      const administrationFirst = await observe('administration first');
      const usersFirst = await observe('users first');

      expect(usersFirst).toEqual(administrationFirst);
      // And what both orders give is the real read, not two equal failures.
      expect(administrationFirst.status).toMatchObject({ status_type: 'accepted' });
      expect(administrationFirst.user).toMatchObject({
        name: 'Pat Member',
        status: { status_type: 'accepted' }
      });
    },
    FRESH_GRAPH_TIMEOUT
  );
});

describe('users does not import administration', () => {
  /**
   * **The order test above cannot see the cycle by itself:** it passes on the code that has
   * the cycle too. This one asks the question directly. `administration.store` is replaced by
   * a module that throws when anything evaluates it, and `users.store` must still import.
   *
   * **To make this go red:** import `administration.store.svelte` anywhere in `users.store`'s
   * import graph (on `dev` before this change, it did: `getLatestStatusForEntity` was read
   * from the administration store).
   */
  it(
    'imports with the administration store unavailable',
    async () => {
      vi.resetModules();
      vi.doMock('$lib/stores/administration.store.svelte', () => {
        throw new Error('users.store imported administration.store');
      });
      try {
        await expect(import('$lib/stores/users.store.svelte')).resolves.toBeDefined();
      } finally {
        vi.doUnmock('$lib/stores/administration.store.svelte');
        vi.resetModules();
      }
    },
    FRESH_GRAPH_TIMEOUT
  );
});
