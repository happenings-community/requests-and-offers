<script lang="ts">
  // Stands in for UserProfile and shows the one prop a test reads.
  let { isCurrentUser }: { user?: unknown; isCurrentUser?: boolean } = $props();
</script>

<p data-testid="is-current-user">{isCurrentUser ? 'yes' : 'no'}</p>
