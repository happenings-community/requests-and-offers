<script lang="ts">
  import { pageTitle } from '$lib/utils/page-title';
  import usersStore from '$lib/stores/users.store.svelte';
  import NavButton from '$lib/components/shared/NavButton.svelte';
  import ProfileUnreadNotice from '$lib/components/users/ProfileUnreadNotice.svelte';
  import UserProfile from '$lib/components/users/UserProfile.svelte';
  import { runEffect } from '$lib/utils/effect';
  import { paths } from '$lib/paths';

  const { currentUser } = $derived(usersStore);

  let error = $state<string | null>(null);

  async function fetchUserData() {
    try {
      await runEffect(usersStore.refreshCurrentUser());
    } catch (err) {
      console.error('Failed to fetch user data:', err);
      // With no profile to show, the notice below says so and the app keeps trying.
      if (currentUser) error = 'Failed to load user data. Please try again later.';
    }
  }

  $effect(() => {
    fetchUserData();
  });
</script>

<svelte:head>
  <title>{pageTitle('My profile')}</title>
</svelte:head>

<section class="flex w-full flex-col items-center">
  {#if error}
    <div class="alert variant-filled-error">
      <p>{error}</p>
    </div>
  {:else if !currentUser && usersStore.profileRead !== 'absent'}
    <ProfileUnreadNotice />
  {:else if !currentUser}
    <div class="flex flex-col items-center">
      <p class="mb-4 text-center text-xl">It looks like you don't have a user profile yet!</p>
      <NavButton href={paths.myProfileCreate()}>Create Profile</NavButton>
    </div>
  {:else}
    <UserProfile user={currentUser} isCurrentUser />
  {/if}
</section>
