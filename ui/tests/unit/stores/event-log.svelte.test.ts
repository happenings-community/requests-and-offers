import { afterEach, beforeEach, expect, it } from 'vitest';
import { flushSync } from 'svelte';
import { eventLog } from '$lib/stores/event-log';
import { storeEventBus } from '$lib/stores/storeEvents';

/** The log reads the whole payload, and an effect that emits must not come to depend on it (#699). */

let stop: () => void = () => undefined;

beforeEach(() => {
  eventLog.clear();
  storeEventBus.clearAll();
});

afterEach(() => stop());

it('an effect that emits a reactive payload does not run again when the payload changes', () => {
  const user = $state({ name: 'Ada', original_action_hash: new Uint8Array(39).fill(1) });
  let runs = 0;
  stop = $effect.root(() => {
    $effect(() => {
      runs++;
      storeEventBus.emit('user:updated', { user: user as never });
    });
  });
  flushSync();
  expect(runs).toBe(1);

  user.name = 'Grace';
  flushSync();
  expect(runs).toBe(1);
  expect(eventLog.entries()).toHaveLength(1);
});
