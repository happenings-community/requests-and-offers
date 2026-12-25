import { describe, it, expect, vi, beforeEach } from 'vitest';
import { Effect as E } from 'effect';
import { encode } from '@msgpack/msgpack';
import { AdministrationEntity } from '$lib/types/holochain';

/**
 * **The order the stores are imported in changes nothing** (Phase 1 gate, PRs 1.6 and 1.7).
 *
 * Each store builds its singleton at module scope with `E.runSync`. While two stores imported
 * each other, the one evaluated second saw the other's binding unset until evaluation
 * finished, and which one that was depended on the bundler's entry order. Neither users nor
 * organizations imports administration any more, so importing administration first, then
 * the other store, and the reverse, must give the same stores and the same answers.
 *
 * Every case starts from a fresh module graph and answers zome calls from one stand-in, so
 * the two orders differ only in the order of the two imports.
 */

const entityHash = new Uint8Array(39).fill(7);

const record = (entry: unknown, fill: number) => ({
  signed_action: {
    hashed: {
      hash: new Uint8Array(39).fill(fill),
      content: { header: { timestamp: 1_700_000_000_000_000 }, data: { type: 'Create' } }
    }
  },
  entry: { Present: { entry: encode(entry) } }
});

/** Zome answers by function name; a list read answers with no links. */
const answers: Record<string, unknown> = {
  get_latest_user_record: record(
    { name: 'Pat Member', nickname: 'pat', user_type: 'advocate', email: 'p@e.org' },
    1
  ),
  get_latest_organization_record: record(
    {
      name: 'Commons Kitchen',
      description: 'A shared kitchen',
      full_legal_name: 'Commons Kitchen Coop',
      email: 'k@e.org',
      urls: [],
      location: 'Montreal'
    },
    3
  ),
  get_organization_members_links: [],
  get_organization_coordinators_links: [],
  get_organization_contacts_links: [],
  get_latest_status_record_for_entity: record(
    { status_type: 'accepted', reason: null, suspended_until: null },
    2
  )
};

type Read = (hash: Uint8Array) => E.Effect<unknown, unknown>;

/** The store that used to import administration back, and how to read one entity through it. */
const partners = {
  users: {
    path: '$lib/stores/users.store.svelte',
    entity: AdministrationEntity.Users,
    read: (store: unknown) => (store as { getLatestUser: Read }).getLatestUser,
    expected: { name: 'Pat Member', status: { status_type: 'accepted' } }
  },
  organizations: {
    path: '$lib/stores/organizations.store.svelte',
    entity: AdministrationEntity.Organizations,
    read: (store: unknown) => (store as { getLatestOrganization: Read }).getLatestOrganization,
    expected: { name: 'Commons Kitchen', status: { status_type: 'accepted' } }
  }
} as const;

type Partner = keyof typeof partners;

/** A fresh module graph transforms every store again: slower than a unit test's default 5 s. */
const FRESH_GRAPH_TIMEOUT = 30_000;

/**
 * Imports administration and `partner` on a fresh graph, administration first or last, and
 * reads one entity through each.
 */
async function observe(partner: Partner, administrationFirst: boolean) {
  vi.resetModules();
  const hc = (await import('$lib/services/HolochainClientService.svelte')).default;
  vi.spyOn(hc, 'waitForConnection').mockResolvedValue(undefined as never);
  const callZome = vi
    .spyOn(hc, 'callZome')
    .mockImplementation(async (_zome: string, fnName: string) => answers[fnName] ?? null);

  const { path, entity, read } = partners[partner];
  const importAdministration = async () =>
    (await import('$lib/stores/administration.store.svelte')).default;
  const importPartner = async () => (await import(path)).default as unknown;

  let administrationStore: unknown;
  let partnerStore: unknown;
  if (administrationFirst) {
    administrationStore = await importAdministration();
    partnerStore = await importPartner();
  } else {
    partnerStore = await importPartner();
    administrationStore = await importAdministration();
  }

  const status = await E.runPromise(
    (
      administrationStore as {
        getLatestStatusForEntity: (
          hash: Uint8Array,
          entity: AdministrationEntity
        ) => E.Effect<unknown, unknown>;
      }
    ).getLatestStatusForEntity(entityHash, entity)
  );
  const read_ = await E.runPromise(read(partnerStore)(entityHash));

  return {
    defined: { administration: administrationStore !== undefined, partner: !!partnerStore },
    administrationKeys: Object.keys(administrationStore as object).sort(),
    partnerKeys: Object.keys(partnerStore as object).sort(),
    status,
    read: read_,
    zomeCalls: callZome.mock.calls.map(([zome, fnName]) => `${zome}.${fnName}`)
  };
}

describe.each(Object.keys(partners) as Partner[])(
  'store import order: administration and %s',
  (partner) => {
    beforeEach(() => {
      vi.restoreAllMocks();
    });

    it(
      'both stores are defined, in either order',
      async () => {
        for (const administrationFirst of [true, false]) {
          const seen = await observe(partner, administrationFirst);
          expect(seen.defined, `administration first: ${administrationFirst}`).toEqual({
            administration: true,
            partner: true
          });
        }
      },
      FRESH_GRAPH_TIMEOUT
    );

    it(
      `importing administration then ${partner}, and the reverse, behave identically`,
      async () => {
        const administrationFirst = await observe(partner, true);
        const partnerFirst = await observe(partner, false);

        expect(partnerFirst).toEqual(administrationFirst);
        // And what both orders give is the real read, not two equal failures.
        expect(administrationFirst.status).toMatchObject({ status_type: 'accepted' });
        expect(administrationFirst.read).toMatchObject(partners[partner].expected);
      },
      FRESH_GRAPH_TIMEOUT
    );
  }
);

describe.each(Object.keys(partners) as Partner[])(
  '%s does not import administration',
  (partner) => {
    /**
     * **The order test above cannot see the cycle by itself:** it passes on the code that has
     * the cycle too. This one asks the question directly. `administration.store` is replaced by
     * a module that throws when anything evaluates it, and the partner store must still import.
     *
     * **To make this go red:** import `administration.store.svelte` anywhere in the partner
     * store's import graph (on `dev` before these changes, both did).
     */
    it(
      'imports with the administration store unavailable',
      async () => {
        vi.resetModules();
        vi.doMock('$lib/stores/administration.store.svelte', () => {
          throw new Error(`${partner}.store imported administration.store`);
        });
        try {
          await expect(import(partners[partner].path)).resolves.toBeDefined();
        } finally {
          vi.doUnmock('$lib/stores/administration.store.svelte');
          vi.resetModules();
        }
      },
      FRESH_GRAPH_TIMEOUT
    );
  }
);
