<script lang="ts">
  import ErrorState from '$lib/components/shared/ErrorState.svelte';
  import usersStore from '$lib/stores/users.store.svelte';
  import { readProfileAgain } from '$lib/composables/domain/users/useProfileRetry.svelte';

  /**
   * Shown where the member's profile would be, when it could not be read. It never offers
   * Create Profile: not being answered is not the same as having no profile. The root layout
   * keeps retrying (`useProfileRetry`), and the page fills in by itself once a read succeeds.
   */
</script>

<div class="mx-auto w-full max-w-2xl p-4" role="status">
  <ErrorState
    title="Your profile hasn't loaded yet"
    body="The app asked the network for it and got no answer. It will keep trying, so you can leave this page open. If you already have a profile, you don't need to create another one."
    retryLabel={usersStore.loading ? 'Trying…' : 'Try now'}
    onretry={readProfileAgain}
  />
</div>
