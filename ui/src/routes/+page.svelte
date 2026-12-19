<script lang="ts">
  import { pageTitle } from '$lib/utils/page-title';
  import { onMount } from 'svelte';
  import usersStore from '$lib/stores/users.store.svelte';
  import ProfileUnreadNotice from '$lib/components/users/ProfileUnreadNotice.svelte';
  import { isHolochainConnected } from '$lib/utils/holochain-client.utils';
  import { formatUserName } from '$lib/schemas/users.schemas';
  import { myMenuItems } from '$lib/navigation/my-menu';
  import { isUserApproved } from '$lib/utils';
  import messagingPresence from '$lib/services/messagingPresence.svelte';
  import { paths } from '$lib/paths';

  let error: string | null = $state(null);
  let isLoading = $state(true);

  // Reactive access to current user - will update when loaded in background
  const currentUser = $derived(usersStore.currentUser);

  // Load stores data after component mounts and Holochain is connected
  onMount(async () => {
    // Wait for Holochain connection
    while (!isHolochainConnected()) {
      await new Promise((resolve) => setTimeout(resolve, 100));
    }

    // App is ready to use - user data will load in background
    isLoading = false;
  });

  // Quick action cards for new users
  const quickActions = [
    {
      title: 'Discover Opportunities',
      description: 'Browse requests from the community and find ways to help',
      icon: '🔍',
      href: paths.requests(),
      color: 'bg-secondary-500 hover:bg-secondary-600'
    },
    {
      title: 'Offer Your Skills',
      description: 'Share your expertise and help others in the community',
      icon: '✨',
      href: paths.offers(),
      color: 'bg-warning-500 hover:bg-warning-600'
    },
    {
      title: 'Explore Community',
      description: 'Connect with other members and organizations',
      icon: '👥',
      href: paths.users(),
      color: 'bg-tertiary-500 hover:bg-tertiary-600'
    }
  ];

  // The member's own cards: the same list as the nav bar's menu.
  const CARD_COLOURS = [
    'bg-tertiary-500 hover:bg-tertiary-600',
    'bg-primary-500 hover:bg-primary-600',
    'bg-secondary-500 hover:bg-secondary-600'
  ];
  const userActivityCards = $derived(
    myMenuItems(!!currentUser, isUserApproved(currentUser), !messagingPresence.isAbsent).map(
      (item, i) => ({
        title: item.label,
        description: item.description,
        icon: item.icon,
        href: item.href,
        color: CARD_COLOURS[i % CARD_COLOURS.length]
      })
    )
  );
</script>

<svelte:head>
  <title>{pageTitle('Home')}</title>
</svelte:head>

<section class="mx-auto w-full max-w-6xl px-4 py-8">
  {#if error}
    <div class="alert variant-filled-error mb-6">
      <p>{error}</p>
      <button class="variant-soft btn btn-sm" onclick={() => (error = null)}>Dismiss</button>
    </div>
  {/if}

  {#if isLoading}
    <div class="flex min-h-[50vh] items-center justify-center">
      <div class="text-center">
        <div class="mb-4">
          <div
            class="mx-auto h-12 w-12 animate-spin rounded-full border-b-2 border-primary-500"
          ></div>
        </div>
        <p class="text-lg text-gray-600">Loading dashboard...</p>
      </div>
    </div>
  {:else}
    <!-- Welcome Section -->
    <div class="mb-12 text-center">
      <h1 class="h1 mb-4 text-primary-700">Welcome to Requests & Offers</h1>
      <p class="mx-auto max-w-2xl text-lg text-gray-600">
        Connect with the Holochain community to exchange skills, resources, and support. Whether
        you're looking for help or offering your expertise, this is your place to collaborate.
      </p>
    </div>

    {#if !currentUser && usersStore.profileRead !== 'absent'}
      <ProfileUnreadNotice />
    {:else if !currentUser}
      <!-- New User Experience -->
      <div class="mb-12">
        <div
          class="mb-8 rounded-xl bg-gradient-to-r from-primary-500 to-secondary-500 p-8 text-white shadow-lg"
        >
          <div class="text-center">
            <h2 class="h2 mb-4">Join the Community</h2>
            <p class="mb-6 text-lg opacity-90">
              Create your profile to start connecting with other Holochain enthusiasts
            </p>
            <a
              href={paths.myProfileCreate()}
              class="variant-filled-secondary btn px-8 py-3 text-lg font-semibold shadow-md transition-all hover:shadow-lg"
            >
              👤 Create Profile
            </a>
          </div>
        </div>

        <!-- Quick Actions for New Users -->
        <div class="grid gap-6 md:grid-cols-3">
          {#each quickActions as action}
            <div
              class="rounded-lg border border-gray-200 bg-white p-6 shadow-md transition-shadow hover:shadow-lg"
            >
              <div class="text-center">
                <div class="mb-4 text-4xl">{action.icon}</div>
                <h3 class="h3 mb-3 text-gray-800">{action.title}</h3>
                <p class="mb-4 text-gray-600">{action.description}</p>
                <a
                  href={action.href}
                  class="btn {action.color} px-6 py-2 font-medium text-white transition-colors"
                >
                  Explore
                </a>
              </div>
            </div>
          {/each}
        </div>
      </div>
    {:else}
      <!-- Existing User Experience -->
      <div class="mb-12">
        <div class="mb-8 rounded-xl border border-gray-200 bg-white p-8 shadow-lg">
          <div class="text-center">
            <h2 class="h2 mb-4 text-primary-700">
              Welcome back, {formatUserName(currentUser?.name)}!
            </h2>
            <p class="mb-6 text-lg text-gray-600">
              Ready to make a difference in the community today?
            </p>
          </div>
        </div>

        <!-- User Activity Cards -->
        <!-- Four cards where there is messaging, three where there is not: no card alone on a row. -->
        <div
          class="mb-8 grid gap-6 {userActivityCards.length > 3
            ? 'md:grid-cols-2 xl:grid-cols-4'
            : 'md:grid-cols-3'}"
        >
          {#each userActivityCards as card}
            <a
              href={card.href}
              class="group rounded-lg border border-gray-200 bg-white p-6 shadow-md transition-all hover:border-primary-300 hover:shadow-lg"
            >
              <div class="text-center">
                <div class="mb-4 text-4xl transition-transform group-hover:scale-110">
                  {card.icon}
                </div>
                <h3 class="h3 mb-3 text-gray-800 transition-colors group-hover:text-primary-700">
                  {card.title}
                </h3>
                <p class="text-gray-600">{card.description}</p>
              </div>
            </a>
          {/each}
        </div>

        <!-- Primary Actions -->
        <div class="grid gap-6 md:grid-cols-2">
          <a
            href={paths.requests()}
            class="group rounded-lg bg-gradient-to-r from-secondary-500 to-secondary-600 p-6 text-white shadow-lg transition-all hover:shadow-xl"
          >
            <div class="flex items-center gap-4">
              <div class="text-4xl transition-transform group-hover:scale-110">📝</div>
              <div>
                <h3 class="h3 mb-2">Browse Requests</h3>
                <p class="opacity-90">Find requests you can help with</p>
              </div>
            </div>
          </a>

          <a
            href={paths.offers()}
            class="group rounded-lg bg-gradient-to-r from-warning-500 to-warning-600 p-6 text-white shadow-lg transition-all hover:shadow-xl"
          >
            <div class="flex items-center gap-4">
              <div class="text-4xl transition-transform group-hover:scale-110">💡</div>
              <div>
                <h3 class="h3 mb-2">Browse Offers</h3>
                <p class="opacity-90">See what help is available</p>
              </div>
            </div>
          </a>
        </div>
      </div>
    {/if}

    <!-- Community Features -->
    <div class="rounded-lg bg-gray-50 p-6 text-center">
      <h3 class="h3 mb-4 text-gray-800">Community Features</h3>
      <div class="grid gap-4 text-sm md:grid-cols-3">
        <div class="flex items-center justify-center gap-2">
          <span class="text-lg">🏷️</span>
          <span class="text-gray-600">Service Types & Skills</span>
        </div>
        <div class="flex items-center justify-center gap-2">
          <span class="text-lg">🤝</span>
          <span class="text-gray-600">Mutual Aid Exchange</span>
        </div>
        <div class="flex items-center justify-center gap-2">
          <span class="text-lg">🏢</span>
          <span class="text-gray-600">Organizations</span>
        </div>
      </div>
      <div class="mt-6 rounded-lg border border-primary-200 bg-primary-50 p-4">
        <h4 class="text-md mb-2 font-semibold text-primary-800">How Exchange Works</h4>
        <p class="text-xs leading-relaxed text-primary-700">
          Our community operates on <strong>mutual aid principles</strong>. Members exchange skills,
          time, and resources based on trust and reciprocity. Create requests for help, offer your
          services, and connect directly with community members to agree on exchanges that work for
          everyone involved.
        </p>
      </div>
    </div>
  {/if}
</section>
