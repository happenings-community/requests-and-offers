import { describe, it, expect, beforeEach } from 'vitest';
import { flushSync } from 'svelte';
import { render, cleanup } from '@testing-library/svelte';
import { Deferred, Effect as E, Exit, Fiber, Option } from 'effect';
import { withLoadingState } from '$lib/utils/store-helpers/core';
import EffectTaskHost from '../../mocks/EffectTaskHost.svelte';
import { counter } from '../../mocks/counter.svelte';
import { taskValue, type useEffectTask } from '$lib/composables/ui/useEffectTask.svelte';

/**
 * A task is a fiber owned by the component that started it. The invariant: mount a component,
 * start a task, unmount it, and the fiber's exit is Interrupted. Without it, `E.runPromise`
 * lets a late response resolve into a destroyed component (#134).
 */

type Task = ReturnType<typeof useEffectTask<string, string>>;

/** Mounts the host and returns its task, with the component's effects flushed. */
function mountTask() {
  let task!: Task;
  const view = render(EffectTaskHost, { props: { onTask: (t: Task) => (task = t) } });
  flushSync();
  return { task, ...view };
}

const exitOf = (task: Task) => Option.getOrThrow(task.exit);

beforeEach(() => cleanup());

describe('a task owned by a component', () => {
  it('interrupts its fiber when the component unmounts, and the exit is Interrupted', async () => {
    const { task, unmount } = mountTask();
    let finalised = false;
    const never = E.never.pipe(
      E.onInterrupt(() =>
        E.sync(() => {
          finalised = true;
        })
      )
    ) as E.Effect<string, string>;

    const fiber = task.run(never);
    await Promise.resolve();
    expect(task.running).toBe(true);

    unmount();

    const result = await E.runPromise(Fiber.await(fiber));
    expect(Exit.isInterrupted(result)).toBe(true);
    expect(finalised).toBe(true);
  });

  it('never writes a late success into a destroyed component', async () => {
    const { task, unmount } = mountTask();
    const gate = E.runSync(Deferred.make<string, string>());
    const fiber = task.run(Deferred.await(gate));

    unmount();
    await E.runPromise(Fiber.await(fiber));
    // The response arrives after the component is gone.
    E.runSync(Deferred.succeed(gate, 'late'));
    await Promise.resolve();

    expect(task.running).toBe(false);
    expect(Exit.isInterrupted(exitOf(task))).toBe(true);
  });

  it('records a success and stops running', async () => {
    const { task } = mountTask();
    const fiber = task.run(E.succeed('done'));
    await E.runPromise(Fiber.await(fiber));

    expect(task.running).toBe(false);
    const result = exitOf(task);
    expect(Exit.isSuccess(result) && result.value).toBe('done');
  });

  it('records a failure as an exit rather than throwing', async () => {
    const { task } = mountTask();
    const fiber = task.run(E.fail('refused'));
    await E.runPromise(Fiber.await(fiber));

    expect(task.running).toBe(false);
    expect(Exit.isFailure(exitOf(task))).toBe(true);
  });

  it('has no exit before it has run', () => {
    const { task } = mountTask();
    expect(Option.isNone(task.exit)).toBe(true);
    expect(task.running).toBe(false);
  });

  it('cancel interrupts the run and records Interrupted', async () => {
    const { task } = mountTask();
    const fiber = task.run(E.never as E.Effect<string, string>);
    task.cancel();
    await E.runPromise(Fiber.await(fiber));

    expect(task.running).toBe(false);
    expect(Exit.isInterrupted(exitOf(task))).toBe(true);
  });

  it('a new run interrupts the one in flight and keeps only the latest exit', async () => {
    const { task } = mountTask();
    const first = task.run(E.never as E.Effect<string, string>);
    const second = task.run(E.succeed('second'));

    const firstExit = await E.runPromise(Fiber.await(first));
    await E.runPromise(Fiber.await(second));

    expect(Exit.isInterrupted(firstExit)).toBe(true);
    // The interrupted run must not overwrite the run that replaced it.
    expect(task.running).toBe(false);
    const result = exitOf(task);
    expect(Exit.isSuccess(result) && result.value).toBe('second');
  });

  it('an interrupted run does not stop the run that replaced it', async () => {
    const { task } = mountTask();
    const gate = E.runSync(Deferred.make<string, string>());
    task.run(E.never as E.Effect<string, string>);
    const second = task.run(Deferred.await(gate));
    await Promise.resolve();
    await Promise.resolve();

    expect(task.running).toBe(true);

    E.runSync(Deferred.succeed(gate, 'ok'));
    await E.runPromise(Fiber.await(second));
    expect(task.running).toBe(false);
  });
});

describe('what the component renders', () => {
  it('re-renders on running, and on taskValue read through $derived', async () => {
    const { task, getByTestId } = mountTask();
    const gate = E.runSync(Deferred.make<string, string>());
    expect(getByTestId('running').textContent).toBe('idle');
    expect(getByTestId('value').textContent).toBe('none');

    const fiber = task.run(Deferred.await(gate));
    flushSync();
    expect(getByTestId('running').textContent).toBe('running');

    E.runSync(Deferred.succeed(gate, 'loaded'));
    await E.runPromise(Fiber.await(fiber));
    flushSync();
    expect(getByTestId('running').textContent).toBe('idle');
    expect(getByTestId('value').textContent).toBe('loaded');
  });
});

describe('run from a component $effect', () => {
  it('does not make the $effect depend on the task: it runs once while the task starts and ends', async () => {
    const gate = E.runSync(Deferred.make<string, string>());
    let effectRuns = 0;
    let task!: Task;
    render(EffectTaskHost, {
      props: {
        onTask: (t: Task) => (task = t),
        runInEffect: Deferred.await(gate),
        onEffectRun: () => effectRuns++
      }
    });
    flushSync();
    expect(task.running).toBe(true);

    E.runSync(Deferred.succeed(gate, 'done'));
    for (let i = 0; i < 5; i++) await Promise.resolve();
    flushSync();

    expect(task.running).toBe(false);
    expect(effectRuns).toBe(1);
  });

  it('does not make the $effect depend on a rune the effect reads when it starts', async () => {
    let effectRuns = 0;
    render(EffectTaskHost, {
      props: {
        onTask: () => undefined,
        runInEffect: E.sync(() => String(counter.count)),
        onEffectRun: () => effectRuns++
      }
    });
    flushSync();
    expect(effectRuns).toBe(1);

    counter.count++;
    flushSync();
    await Promise.resolve();
    flushSync();

    expect(effectRuns).toBe(1);
  });
});

describe('a chain of replacements', () => {
  it('starts the last run only after the first has finished interrupting', async () => {
    const { task } = mountTask();
    const order: string[] = [];
    const slowFinalizer = E.never.pipe(
      E.onInterrupt(() =>
        E.sleep('20 millis').pipe(E.zipRight(E.sync(() => order.push('A finalised'))))
      )
    ) as E.Effect<string, string>;

    task.run(slowFinalizer);
    await Promise.resolve();
    task.run(E.never as E.Effect<string, string>);
    await Promise.resolve();
    const last = task.run(E.sync(() => (order.push('C started'), 'C')));

    await E.runPromise(Fiber.await(last));
    expect(order).toEqual(['A finalised', 'C started']);
  });
});

describe('cancel or unmount while a replacement waits for the run it replaces', () => {
  /** A run that takes `20 millis` to finish interrupting, and a replacement that must wait for it. */
  const startReplacement = (task: Task, order: string[]) => {
    const slowFinalizer = E.never.pipe(
      E.onInterrupt(() =>
        E.sleep('20 millis').pipe(E.zipRight(E.sync(() => order.push('A finalised'))))
      )
    ) as E.Effect<string, string>;
    task.run(slowFinalizer);
    return task.run(E.sync(() => (order.push('B started'), 'B')));
  };

  it('cancel during the wait: the replacement never starts and ends Interrupted', async () => {
    const { task } = mountTask();
    const order: string[] = [];
    await Promise.resolve();
    const replacement = startReplacement(task, order);
    await Promise.resolve();
    expect(task.running).toBe(true);

    task.cancel();
    const result = await E.runPromise(Fiber.await(replacement));

    expect(Exit.isInterrupted(result)).toBe(true);
    expect(order).toEqual(['A finalised']);
    expect(task.running).toBe(false);
    expect(Exit.isInterrupted(exitOf(task))).toBe(true);
  });

  it('unmount during the wait: the replacement never starts and ends Interrupted', async () => {
    const { task, unmount } = mountTask();
    const order: string[] = [];
    await Promise.resolve();
    const replacement = startReplacement(task, order);
    await Promise.resolve();

    unmount();
    const result = await E.runPromise(Fiber.await(replacement));

    expect(Exit.isInterrupted(result)).toBe(true);
    expect(order).toEqual(['A finalised']);
    expect(task.running).toBe(false);
    expect(Exit.isInterrupted(exitOf(task))).toBe(true);
  });
});

describe('a replacement and a store loading flag', () => {
  it('keeps the flag raised while the replacement runs: the replaced run finishes first', async () => {
    const { task } = mountTask();
    const state = { loading: false };
    const setters = {
      setLoading: (value: boolean) => {
        state.loading = value;
      },
      setError: () => undefined
    };
    const fetch = (effect: E.Effect<string, never>) => withLoadingState(() => effect)(setters);

    task.run(fetch(E.never as E.Effect<string, never>));
    await Promise.resolve();
    expect(state.loading).toBe(true);

    const gate = E.runSync(Deferred.make<string, never>());
    const second = task.run(fetch(Deferred.await(gate)));
    for (let i = 0; i < 5; i++) await Promise.resolve();
    // The first run's interruption lowered the flag before the second raised it again.
    expect(state.loading).toBe(true);

    E.runSync(Deferred.succeed(gate, 'ok'));
    await E.runPromise(Fiber.await(second));
    expect(state.loading).toBe(false);
  });
});

describe('taskValue', () => {
  it('is undefined before the task has run', () => {
    const { task } = mountTask();
    expect(taskValue(task)).toBeUndefined();
  });

  it('is the value of a successful run', async () => {
    const { task } = mountTask();
    await E.runPromise(Fiber.await(task.run(E.succeed('done'))));
    expect(taskValue(task)).toBe('done');
  });

  it('is undefined after a failure and after an interruption', async () => {
    const { task } = mountTask();
    await E.runPromise(Fiber.await(task.run(E.fail('refused'))));
    expect(taskValue(task)).toBeUndefined();

    const fiber = task.run(E.never as E.Effect<string, string>);
    task.cancel();
    await E.runPromise(Fiber.await(fiber));
    expect(taskValue(task)).toBeUndefined();
  });
});
