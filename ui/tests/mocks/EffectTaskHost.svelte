<script lang="ts">
  import { untrack } from 'svelte';
  import type { Effect } from 'effect';
  import { useEffectTask, taskValue } from '$lib/composables/ui/useEffectTask.svelte';

  type Task = ReturnType<typeof useEffectTask<string, string>>;

  /**
   * Hands the component's task to the test, which drives it the way a component's script would.
   * With `runInEffect`, the host also starts that effect from its own `$effect`, as a component
   * does, and reports each time that `$effect` runs.
   */
  let {
    onTask,
    runInEffect,
    onEffectRun
  }: {
    onTask: (task: Task) => void;
    runInEffect?: Effect.Effect<string, string>;
    onEffectRun?: () => void;
  } = $props();

  // The host hands the task out once, at mount.
  const task = useEffectTask<string, string>();
  untrack(() => onTask)(task);

  const value = $derived(taskValue(task));

  $effect(() => {
    if (!runInEffect) return;
    onEffectRun?.();
    task.run(runInEffect);
  });
</script>

<p data-testid="running">{task.running ? 'running' : 'idle'}</p>
<p data-testid="value">{value ?? 'none'}</p>
