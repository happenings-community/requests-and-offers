import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { decode, encode } from '@msgpack/msgpack';
import { eventLog } from '$lib/stores/event-log';
import { recordZomeSignal, recordZomeSignals, SIGNALLING_ZOMES } from '$lib/stores/signal-log';
import type { ZomeName } from '$lib/services/HolochainClientService.svelte';

/**
 * The domain zomes' signals, decoded and kept in the dev-only event log (#629). The payloads
 * go through msgpack first, as they do on the way from the conductor.
 */

const HASH = new Uint8Array(39).fill(1);
const AUTHOR = new Uint8Array(39).fill(2);

const action = (type: string) => ({
  hashed: {
    hash: HASH,
    content: {
      header: {
        author: AUTHOR,
        timestamp: 1_798_000_000_000_000,
        action_seq: 7,
        prev_action: HASH
      },
      data: { type }
    }
  },
  signature: new Uint8Array(64)
});
const wire = (payload: unknown) => decode(encode(payload));
const user = { type: 'User', name: 'Ada', email: 'ada@example.org' };

beforeEach(() => eventLog.clear());
afterEach(() => vi.unstubAllEnvs());

describe('a domain zome signal reaches the event log', () => {
  it.each([
    ['LinkCreated', { link_type: 'AllRequests' }, 'AllRequests'],
    ['LinkDeleted', { link_type: 'ActiveRequests' }, 'ActiveRequests'],
    ['EntryCreated', { app_entry: user }, 'User'],
    ['EntryUpdated', { app_entry: user, original_app_entry: user }, 'User'],
    ['EntryDeleted', { original_app_entry: user }, 'User']
  ])('%s', (type, fields, subject) => {
    recordZomeSignal('users_organizations', wire({ type, action: action('Create'), ...fields }));

    expect(eventLog.entries()).toMatchObject([
      {
        event: 'signal:users_organizations',
        origin: 'signal',
        payload: { type, subject, action: HASH }
      }
    ]);
  });

  it('keeps no field of the entry', () => {
    recordZomeSignal(
      'users_organizations',
      wire({ type: 'EntryCreated', action: action('Create'), app_entry: user })
    );
    expect(eventLog.export()).not.toContain('Ada');
    expect(eventLog.export()).not.toContain('example.org');
  });

  it.each([
    ['a variant this build does not know', { type: 'StatusChanged', action: action('Create') }],
    [
      'an entry with no type',
      { type: 'EntryCreated', action: action('Create'), app_entry: { name: 'Ada' } }
    ],
    ['no action', { type: 'LinkCreated', link_type: 'AllRequests' }],
    ['nothing', null],
    ['text', 'Ada']
  ])('%s is logged as malformed, never thrown, and quotes no value', (_case, payload) => {
    expect(() => recordZomeSignal('requests', wire(payload))).not.toThrow();

    expect(eventLog.entries()).toMatchObject([
      { event: 'signal:requests', origin: 'signal', payload: { type: 'Malformed' } }
    ]);
    expect(eventLog.export()).not.toContain('Ada');
  });

  it('says which field a malformed signal is missing', () => {
    recordZomeSignal('requests', wire({ type: 'LinkCreated', link_type: 'AllRequests' }));
    expect(eventLog.entries()[0].payload).toMatchObject({ at: ['action'] });
  });
});

describe('recordZomeSignals', () => {
  const client = () => {
    const handlers = new Map<ZomeName, (payload: unknown) => void>();
    const onZomeSignal = vi.fn((zome: ZomeName, handler: (payload: unknown) => void) => {
      handlers.set(zome, handler);
      return () => void handlers.delete(zome);
    });
    return { handlers, onZomeSignal };
  };

  it('listens to the six domain zomes until it is stopped', () => {
    const fake = client();
    const stop = recordZomeSignals(fake);
    expect([...fake.handlers.keys()].sort()).toEqual([...SIGNALLING_ZOMES].sort());

    fake.handlers.get('offers')!(
      wire({ type: 'LinkCreated', action: action('CreateLink'), link_type: 'AllOffers' })
    );
    expect(eventLog.entries()[0].event).toBe('signal:offers');

    stop();
    expect(fake.handlers.size).toBe(0);
  });

  it('listens to nothing in a production build', () => {
    vi.stubEnv('DEV', false);
    const fake = client();
    recordZomeSignals(fake)();
    expect(fake.onZomeSignal).not.toHaveBeenCalled();
  });
});

describe('the Rust enum is still the one the schema reads', () => {
  const zomes = '../dnas/requests_and_offers/zomes';
  const rust = (path: string) =>
    readFileSync(`${zomes}/${path}/src/lib.rs`, 'utf8').replace(/^\s*\/\/.*$/gm, '');

  it.each(SIGNALLING_ZOMES)('%s', (zome) => {
    const signal = rust(`coordinator/${zome}`).match(
      /#\[serde\(tag = "type"\)\]\s*pub enum Signal \{([\s\S]*?)\n\}/
    );
    const variants = [...signal![1].matchAll(/(\w+) \{([^}]*)\}/g)].map(([, name, fields]) => [
      name,
      [...fields.matchAll(/(\w+):/g)].map(([, field]) => field)
    ]);
    expect(Object.fromEntries(variants)).toEqual({
      LinkCreated: ['action', 'link_type'],
      LinkDeleted: ['action', 'link_type'],
      EntryCreated: ['action', 'app_entry'],
      EntryUpdated: ['action', 'app_entry', 'original_app_entry'],
      EntryDeleted: ['action', 'original_app_entry']
    });
    // The entry's own type is what `subject` reads, and a link type is its bare name.
    const integrity = rust(`integrity/${zome}`);
    expect(integrity).toMatch(/#\[serde\(tag = "type"\)\]\s*#\[hdk_entry_types\]/);
    expect(integrity).toMatch(/#\[derive\(Serialize, Deserialize\)\]\s*#\[hdk_link_types\]/);
  });
});
