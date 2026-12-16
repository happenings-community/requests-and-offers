<script lang="ts">
  import Bars from '$lib/components/shared/svg/bars.svelte';
  import messagingPresence from '$lib/services/messagingPresence.svelte';
  import {
    getDrawerStore,
    popup,
    type DrawerSettings,
    type PopupSettings
  } from '@skeletonlabs/skeleton';
  import NavDropdown from '$lib/components/shared/NavDropdown.svelte';
  import NavIcon from '$lib/components/shared/svg/NavIcon.svelte';
  import NavTip from '$lib/components/shared/NavTip.svelte';
  import { useNavCounts, shownCount } from '$lib/navigation/nav-counts.svelte';
  import { page } from '$app/state';
  import { getUserPictureUrl, isUserApproved } from '$lib/utils';
  import { myProfileItems } from '$lib/navigation/my-menu';
  import { adminMenuItems, adminWaiting } from '$lib/navigation/admin-menu';
  import NetworkStatusPopup from '$lib/components/network/NetworkStatusPopup.svelte';
  import usersStore from '$lib/stores/users.store.svelte';
  import administrationStore from '$lib/stores/administration.store.svelte';
  import exchangesStore from '$lib/stores/exchanges.store.svelte';
  import { runEffect } from '$lib/utils/effect';
  import { ADMIN_SHORTCUT_HINT } from '$lib/utils/admin-shortcut';
  import { onMount, untrack } from 'svelte';
  import { needsSelfAcceptance, SELF_ACCEPTANCE_LABEL } from '$lib/utils/progenitor-hint';
  import { storeEventBus } from '$lib/stores/storeEvents';
  import {
    getConnectionStatusContext,
    type ConnectionStatus
  } from '$lib/context/connection-status.context.svelte';
  import { paths } from '$lib/paths';

  // Props for connection status
  type Props = {
    connectionStatus?: ConnectionStatus;
    lastPingTime?: Date | null;
    pingError?: string | null;
    networkSeed?: string | null;
    networkInfo?: { dnaHash: string; roleName: string } | null;
  };

  const { connectionStatus, lastPingTime, pingError, networkSeed, networkInfo }: Props = $props();

  /**
   * **Each nav bar's network details have a name of their own.** The popup finds its panel
   * once, by name, anywhere in the page, and the app has two nav bars (the admin pages
   * draw their own). With one shared name, a bar drawn while the other was still on the
   * page could bind to that bar's panel, which then went away, and the dot opened
   * nothing until the bar was drawn again.
   */
  const barId = $props.id();
  const statusPopupTarget = `popupStatus-${barId}`;
  const popupStatus: PopupSettings = {
    // Represents the type of event that opens/closed the popup
    event: 'click',
    // Matches the data-popup value on this bar's own popup element
    target: statusPopupTarget,
    // Defines which side of your trigger the popup will appear
    placement: 'bottom'
  };

  // Get connection status from context as fallback
  const connectionContext = getConnectionStatusContext();

  // Use props first, then context, then default
  const finalConnectionStatus = $derived(
    connectionStatus ?? connectionContext?.connectionStatus() ?? 'checking'
  );

  const currentUser = $derived(usersStore.currentUser);
  const myPicture = $derived(currentUser ? getUserPictureUrl(currentUser) : undefined);
  const agentIsAdministrator = $derived(administrationStore.agentIsAdministrator);
  const showSetupHint = $derived(
    needsSelfAcceptance(agentIsAdministrator, currentUser?.status?.status_type)
  );
  const drawerStore = getDrawerStore();
  const drawerSettings: DrawerSettings = {
    id: 'menu-drawer',
    width: 'w-1/2 sm:w-1/3',
    bgDrawer: 'bg-primary-500'
  };

  function openDrawer() {
    drawerStore.open(drawerSettings);
  }

  /** The page this link leads to is the one open, or one beneath it. */
  const isCurrent = (href: string) =>
    page.url.pathname === href || page.url.pathname.startsWith(`${href}/`);

  // **My Listings and My Exchanges are links on the bar, and Messages an envelope**
  // (Sam, 16 November): they are among the most visited screens, and a dropdown named
  // for the member hid them. The menu under the member's picture is their profile.
  // My Listings comes first (Anita, 24 November); the drawer and the home page's cards
  // follow the same order (`my-menu.ts`).
  //
  // **The member's own screens are for accepted members** (#349 review, Sam 17 November):
  // My Exchanges, My Listings and Messages all sit behind the Members only wall, so a
  // pending or suspended member gets no links that end there.
  const accepted = $derived(isUserApproved(currentUser));
  // The counts (unopened conversations on the envelope; exchanges waiting on My Exchanges
  // only where there is no messaging) come from one place, which the drawer reads too.
  const counts = useNavCounts();

  // **The envelope is only here when this network has messaging** (R121, brief H4). Read
  // from the DNA through H2's module, which is the one question shared chrome may ask.
  // Not read yet counts as present, so it is there from the first frame and disappears
  // only if the DNA says this network has no messaging. It has no word on screen, so its
  // name, and the count in words, are in its label and its tooltip.
  const messagesLabel = $derived(
    counts.unreadCount ? `Messages, ${counts.totalLabel}` : 'Messages'
  );

  onMount(() => {
    const refresh = () => {
      if (!usersStore.currentUser) return;
      runEffect(exchangesStore.refreshMyExchanges()).catch(() => {});
      // Messaging's half of this poll moved to the root layout with the badge (H4): the
      // nav bar has no messaging timing of its own. #51 replaces both with a signal.
    };
    refresh();
    const interval = setInterval(refresh, 15000);

    // Accepting yourself on the members page updates the admin list but not your own profile
    // in the users store, so the setup hint would stay until a reload. While it shows,
    // re-read your profile whenever a member's status changes.
    const stopListening = storeEventBus.on('user:status:updated', () => {
      if (showSetupHint) runEffect(usersStore.refreshCurrentUser()).catch(() => {});
    });

    return () => {
      clearInterval(interval);
      stopListening();
    };
  });

  // The Admin menu (#359), with who is waiting to be accepted. Read from the
  // store's lists, which the admin pages fill too; refreshed while the member
  // is an administrator, once a minute, so a new application shows without a
  // visit to the dashboard. The refresh is the background kind for the
  // administration store: no loading flag there, and its answer is dropped if
  // the administrator wrote a status while it was on its way, so a tick never
  // undoes a suspend on screen (#340). It reads each entry through the users
  // and organisations stores, whose loading flags do rise during a tick; nothing
  // an administrator with a profile sees hides behind them (review of 15 November).
  // A read that only counts, whatever the network's size, is #499.
  const adminItems = $derived(
    adminMenuItems(adminWaiting(administrationStore.allUsers, administrationStore.allOrganizations))
  );
  const adminWaitingCount = $derived(
    agentIsAdministrator ? adminItems.reduce((n, item) => n + (item.badge ?? 0), 0) : 0
  );

  // The menu button is the whole bar on a narrow window, so it carries the counts too:
  // the member's own and, for an administrator, who is waiting to be accepted.
  const menuButtonCount = $derived(counts.total + adminWaitingCount);
  const menuButtonLabel = $derived(
    [
      'Open navigation menu',
      counts.totalLabel,
      adminWaitingCount ? `${adminWaitingCount} waiting to be accepted` : ''
    ]
      .filter(Boolean)
      .join(', ')
  );

  $effect(() => {
    if (!agentIsAdministrator) return;
    const refresh = () => {
      runEffect(administrationStore.refreshLists()).catch(() => {});
    };
    // The fetches write the lists this component reads; untrack keeps that
    // write from re-running the effect that started it.
    untrack(refresh);
    const interval = setInterval(refresh, 60000);
    return () => clearInterval(interval);
  });

  const communityItems = [
    {
      href: paths.users(),
      label: 'All Users',
      icon: '👥',
      description: 'Browse community members'
    },
    {
      href: paths.organizations(),
      label: 'Organizations',
      icon: '🏢',
      description: 'Explore organizations and teams'
    },
    // Resources held only this, so it joined Community.
    {
      href: paths.serviceTypes(),
      label: 'Service Types',
      icon: '🏷️',
      description: 'Browse available skill categories'
    }
  ];

  // Connection status helpers
  function getConnectionColour(status: typeof finalConnectionStatus): string {
    switch (status) {
      case 'connected':
        return 'bg-green-400';
      case 'checking':
      case 'alone':
        return 'bg-yellow-300';
      case 'disconnected':
        return 'bg-orange-400';
      case 'offline':
      case 'error':
        return 'bg-red-500';
      default:
        return 'bg-yellow-300';
    }
  }

  function getConnectionText(status: typeof finalConnectionStatus): string {
    switch (status) {
      case 'connected':
        return 'Connected';
      case 'checking':
        return 'Checking...';
      case 'disconnected':
        return 'Disconnected';
      case 'alone':
        return 'Online, no peers';
      case 'offline':
        return 'Offline';
      case 'error':
        return 'Error';
      default:
        return 'Unknown';
    }
  }
</script>

<nav class="flex h-20 w-full items-center justify-between bg-primary-500 px-4 shadow-lg">
  <!-- Logo Section -->
  <div class="flex items-center">
    <a href="/" class="flex items-center gap-3 transition-opacity hover:opacity-80">
      <img src="/hAppeningsCIClogo.png" alt="hAppenings Community Logo" class="h-12 w-12" />
      <!-- The title: beside the hamburger on a narrow screen, and on the desktop bar only
           where there is room for it beside the member's own screens. -->
      <span
        class="hidden whitespace-nowrap text-lg font-bold text-white sm:block lg:hidden 2xl:block"
        >Requests & Offers</span
      >
    </a>
  </div>

  <!-- Desktop Navigation -->
  <div class="hidden items-center gap-4 lg:flex xl:gap-6">
    <!-- Primary Actions -->
    <div class="flex items-center gap-3 xl:gap-4">
      <a
        href={paths.requests()}
        class="variant-filled-secondary btn px-6 py-2 font-semibold shadow-md transition-colors hover:variant-filled-tertiary hover:shadow-lg"
        aria-label="Browse requests - discover opportunities to help"
      >
        📝 Requests
      </a>
      <a
        href={paths.offers()}
        class="variant-filled-warning btn px-6 py-2 font-semibold shadow-md transition-colors hover:variant-filled-error hover:shadow-lg"
        aria-label="Browse offers - see how others can help you"
      >
        💡 Offers
      </a>
    </div>

    <!-- Secondary Navigation: the member's own screens, then Community -->
    <div class="flex items-center gap-1 text-white xl:gap-3">
      {#if accepted}
        <a
          href={paths.myListings()}
          class="group relative inline-flex items-center gap-1.5 whitespace-nowrap rounded px-2 py-2 transition-colors hover:text-secondary-300 focus:outline-none focus:ring-2 focus:ring-secondary-300 aria-[current=page]:bg-white/15"
          aria-current={isCurrent(paths.myListings()) ? 'page' : undefined}
        >
          <NavIcon name="listings" />
          <span class="sr-only xl:not-sr-only">My Listings</span>
          <NavTip text="My Listings" class="xl:hidden" />
        </a>
        <a
          href={paths.exchanges()}
          class="group relative inline-flex items-center gap-1.5 whitespace-nowrap rounded px-2 py-2 transition-colors hover:text-secondary-300 focus:outline-none focus:ring-2 focus:ring-secondary-300 aria-[current=page]:bg-white/15"
          aria-current={isCurrent(paths.exchanges()) ? 'page' : undefined}
          data-testid="nav-exchanges"
        >
          <NavIcon name="exchanges" />
          <!-- The word only where the bar has room for it; a screen reader always has it. -->
          <span class="sr-only xl:not-sr-only">My Exchanges</span>
          <NavTip text="My Exchanges" class="xl:hidden" />
          {#if counts.exchangesBadge}
            <span class="badge bg-white px-1.5 py-0 text-xs font-semibold text-primary-700"
              ><span aria-hidden="true">{shownCount(counts.exchangesBadge)}</span><span
                class="sr-only">{counts.exchangesBadge} waiting on you</span
              ></span
            >
          {/if}
        </a>
      {/if}

      <NavDropdown title="Community" icon="community" items={communityItems} alignRight={true} />
    </div>

    <!-- Messages: an envelope, beside the status and the member's picture -->
    {#if accepted && !messagingPresence.isAbsent}
      <a
        href={paths.messages()}
        class="group relative inline-flex h-10 w-10 items-center justify-center rounded text-white transition-colors hover:text-secondary-300 focus:outline-none focus:ring-2 focus:ring-secondary-300 aria-[current=page]:bg-white/15"
        aria-label={messagesLabel}
        aria-current={isCurrent(paths.messages()) ? 'page' : undefined}
        data-testid="nav-messages"
      >
        <NavIcon name="mail" class="h-6 w-6" />
        <NavTip text={messagesLabel} />
        {#if counts.unreadCount}
          <span
            class="badge absolute -right-1 -top-0.5 bg-white px-1.5 py-0 text-xs font-semibold text-primary-700 ring-2 ring-primary-500"
            aria-hidden="true">{shownCount(counts.unreadCount)}</span
          >
        {/if}
      </a>
    {/if}

    <!-- Connection Status Indicator: a button, so it reads as one -->
    <button
      type="button"
      class="flex cursor-pointer items-center gap-2 rounded-lg border border-white/20 bg-white/10 px-3 py-2 backdrop-blur-sm transition-colors hover:bg-white/20 focus:outline-none focus:ring-2 focus:ring-secondary-300"
      aria-label={`Connection status: ${getConnectionText(finalConnectionStatus)}. Show network details`}
      title="Network details"
      use:popup={popupStatus}
    >
      <!-- A drawn dot, not an emoji: emoji do not render in every desktop build. -->
      <span
        class="block h-3 w-3 rounded-full {getConnectionColour(finalConnectionStatus)}"
        aria-hidden="true"
        data-status={finalConnectionStatus}
      ></span>
    </button>

    <!-- Admin Access -->
    {#if agentIsAdministrator}
      <!-- #411's Admin menu, with #361's hint for a progenitor who has not yet accepted
           their own membership: the dot and pulse sit on the menu button. -->
      <div class="relative text-white">
        <NavDropdown
          title="Admin"
          items={adminItems}
          badgeLabel="waiting to be accepted"
          alignRight={true}
          hint={showSetupHint ? SELF_ACCEPTANCE_LABEL : undefined}
          footer={ADMIN_SHORTCUT_HINT}
        />
        {#if showSetupHint}
          <!-- Red stays on the dot: elsewhere in the app red means danger. -->
          <span
            class="pointer-events-none absolute inset-0 ring-2 ring-white rounded-token motion-safe:animate-pulse"
            aria-hidden="true"
          ></span>
          <span
            class="pointer-events-none absolute -right-1 -top-1 h-3 w-3 rounded-full bg-error-500 ring-2 ring-primary-500"
            aria-hidden="true"
          ></span>
        {/if}
      </div>
    {/if}

    <!-- The member's own menu: their picture and name, top right -->
    {#if currentUser}
      <div class="text-white">
        <NavDropdown
          title={currentUser.name}
          avatar={myPicture}
          items={myProfileItems(true)}
          alignRight={true}
        />
      </div>
    {:else}
      {@const [profileLink] = myProfileItems(usersStore.profileRead !== 'absent')}
      <a
        href={profileLink.href}
        class="variant-ringed-secondary btn border-2 px-4 py-2 text-sm text-white transition-colors hover:variant-filled-secondary"
        >{profileLink.label}</a
      >
    {/if}
  </div>

  <!-- Below the desktop bar: Requests and Offers stay in the bar in their own colours, beside
       the menu button, so the app's identity does not vanish on a phone (#350, #387). Their
       emoji show from 640px, so the three fit a 320px screen. Each is at least 44px tall. -->
  <div class="flex items-center gap-2 lg:hidden">
    <a
      href={paths.requests()}
      class="variant-filled-secondary btn min-h-11 px-3 text-sm font-semibold shadow-md transition-colors hover:variant-filled-tertiary"
      aria-label="Browse requests - discover opportunities to help"
      data-testid="bar-requests"
    >
      <span class="mr-1.5 hidden sm:inline" aria-hidden="true">📝</span>Requests
    </a>
    <a
      href={paths.offers()}
      class="variant-filled-warning btn min-h-11 px-3 text-sm font-semibold shadow-md transition-colors hover:variant-filled-error"
      aria-label="Browse offers - see how others can help you"
      data-testid="bar-offers"
    >
      <span class="mr-1.5 hidden sm:inline" aria-hidden="true">💡</span>Offers
    </a>

    <!-- The menu button in the design system's on-violet style: gold means Requests. -->
    <button
      class="btn relative min-h-11 min-w-11 border border-white/20 bg-white/10 px-3 transition-colors hover:bg-white/20"
      onclick={openDrawer}
      aria-label={menuButtonLabel}
      data-testid="menu-button"
    >
      <Bars svgClass="fill-white h-6 w-6" />
      {#if menuButtonCount}
        <span
          class="badge absolute -right-1.5 -top-1.5 bg-white px-1.5 py-0 text-xs font-semibold text-primary-700 ring-2 ring-primary-500"
          aria-hidden="true">{shownCount(menuButtonCount)}</span
        >
      {/if}
    </button>
  </div>
</nav>

<!-- Popup Status -->
<NetworkStatusPopup
  target={statusPopupTarget}
  {connectionStatus}
  {lastPingTime}
  {pingError}
  {networkSeed}
  {networkInfo}
/>
