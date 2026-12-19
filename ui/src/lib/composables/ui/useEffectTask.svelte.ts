import { untrack } from 'svelte';
import { Effect as E, Exit, Fiber, Option } from 'effect';

/**
 * What a task has produced: nothing yet (`none`), or the exit of its last run.
 * An interrupted run is an exit too, so a component can tell "cancelled" from "never ran".
 */
export type TaskExit<A, Err> = Option.Option<Exit.Exit<A, Err>>;

/**
 * Runs an already-provided Effect as a fiber owned by the calling component.
 *
 * `E.runPromise` returns a Promise and no fiber, so a component that unmounts mid-fetch
 * cannot stop its own work: the request resolves into a destroyed component. A task is a
 * fiber the component owns, interrupted when the component's effect scope tears down, so a
 * late response can never write into a destroyed component.
 *
 * **For reads only.** Interrupting a task stops the UI waiting; it does not stop a zome call:
 * `wrapZomeCall` ignores the abort signal and the conductor runs a sent call to its end. Letting
 * go of a read when its component closes is right. A write, once sent, completes on the conductor
 * whether or not the page is still open, and the store's follow-up (cache update, event) must run
 * with it, so a write run as a task and interrupted mid-save would commit but skip that follow-up.
 * Writes stay with the store (or an uninterruptible run), and showing their in-flight state at its
 * real status (sending, then done or failed) belongs to issue #654.
 *
 * Call it once, during component initialisation, like any rune-based composable:
 *
 * ```svelte
 * const statusTask = useEffectTask<UIStatus, AdministrationError>();
 * $effect(() => { statusTask.run(administrationStore.getLatestStatusForEntity(hash)); });
 * ```
 *
 * Starting a run while one is in flight interrupts the first, waits for that interruption to
 * finish, then starts the new one; only the latest run's exit is kept. The effect must have its
 * services provided already (`R` is `never`).
 *
 * Call `run` from an `$effect` or an event handler, not from the script body: the teardown that
 * interrupts the fiber is registered by the composable's own `$effect`, which has not run yet
 * while the script body executes.
 */
export function useEffectTask<A, Err>() {
  let running = $state(false);
  let exit = $state<TaskExit<A, Err>>(Option.none());
  let fiber: Fiber.RuntimeFiber<A, Err> | null = null;
  /** Identifies the latest run, so an interrupted run cannot overwrite its replacement's state. */
  let generation = 0;

  const interrupt = (target: Fiber.RuntimeFiber<A, Err>) => {
    E.runFork(Fiber.interrupt(target));
  };

  const run = (effect: E.Effect<A, Err>): Fiber.RuntimeFiber<A, Err> => {
    const previous = fiber;
    const mine = ++generation;
    running = true;
    // The replacement starts only once the run it replaces has finished interrupting, so the
    // old run's finalizers (a store lowering its `loading` flag) cannot land after the new run
    // has begun and undo what it set. The wait is uninterruptible, so a chain of replacements
    // (C replacing B while B still waits for A) also waits for A.
    const body = previous
      ? E.uninterruptible(Fiber.interrupt(previous)).pipe(E.zipRight(effect))
      : effect;
    let finished = false;
    // `runFork` starts the fiber synchronously, so whatever the effect reads before its first
    // async step would otherwise become a dependency of the caller's `$effect`, and a change
    // to it (a connection flag, say) would start the run again.
    const started = untrack(() =>
      E.runFork(
        body.pipe(
          E.onExit((result) =>
            E.sync(() => {
              finished = true;
              if (mine !== generation) return;
              exit = Option.some(result);
              running = false;
              fiber = null;
            })
          )
        )
      )
    );
    // An effect that completes synchronously has already run its exit above; keep `fiber` null.
    // A plain local, not `running`: reading a rune here would make the caller's `$effect`
    // depend on it, and every run would start the effect again.
    if (!finished && mine === generation) fiber = started;
    return started;
  };

  const cancel = () => {
    if (fiber) interrupt(fiber);
  };

  // The teardown of the component's effect scope. An interrupted fiber records its own
  // interrupted exit, so a destroyed component is left with `Interrupted`, never a late success.
  $effect(() => cancel);

  return {
    get running() {
      return running;
    },
    get exit() {
      return exit;
    },
    run,
    cancel
  };
}

/**
 * The value of a task's last run, or `undefined` while there is none: before it has run,
 * while it runs for the first time, and after a failure or an interruption.
 * It reads `task.exit`, so inside `$derived` or a template it stays reactive.
 */
export function taskValue<A, Err>(task: { readonly exit: TaskExit<A, Err> }): A | undefined {
  return Option.match(task.exit, {
    onNone: () => undefined,
    onSome: (result) => (Exit.isSuccess(result) ? result.value : undefined)
  });
}
