<script lang="ts">
  import '../app.postcss';
  import { onDestroy, onMount } from 'svelte';
  import type { Snippet } from 'svelte';
  import type { AgentPubKey } from '@holochain/client';
  import usersStore from '$lib/stores/users.store.svelte';
  import hc from '$lib/services/HolochainClientService.svelte';
  import messagingPresence from '$lib/services/messagingPresence.svelte';
  // The layout is the one place that may see both sides of the seam, which is why the
  // extension points are plugged in here and nowhere else (brief H4).
  import { setReachPerson } from '$lib/extensions/reach-person';
  import { setUnreadCount } from '$lib/extensions/unread-count';
  import { setShareListing } from '$lib/extensions/share-listing';
  import { setBackToChat } from '$lib/extensions/back-to-chat';
  import { setFirstContact } from '$lib/extensions/first-contact';
  import GoToChat from '$lib/components/messaging/GoToChat.svelte';
  import ShareListing from '$lib/components/messaging/ShareListing.svelte';
  import BackToConversation from '$lib/components/messaging/BackToConversation.svelte';
  import FirstContactLink from '$lib/components/messaging/FirstContactLink.svelte';
  import messagingStore from '$lib/stores/messaging.store.svelte';
  import { useMessagingWhileSignedIn } from '$lib/composables/domain/messaging/useMessagingWhileSignedIn.svelte';
  import { unopenedConversations } from '$lib/utils/messaging-threads';
  import { initializeHotReload } from '@theweave/api';
  import weaveStore from '$lib/stores/weave.store.svelte';
  import {
    Modal,
    Drawer,
    Toast,
    ConicGradient,
    type ConicStop,
    getDrawerStore
  } from '@skeletonlabs/skeleton';
  import { initializeStores as skeletonInitializeStores } from '@skeletonlabs/skeleton';
  import { goto } from '$app/navigation';
  import { computePosition, autoUpdate, offset, shift, flip, arrow } from '@floating-ui/dom';
  import { storePopup } from '@skeletonlabs/skeleton';
  import { page } from '$app/state';
  import MenuDrawer from '$lib/components/shared/drawers/MenuDrawer.svelte';
  import hreaStore from '$lib/stores/hrea.store.svelte';
  import { recordZomeSignals } from '$lib/stores/signal-log';
  import { initializeCoordination } from '$lib/stores/store-coordination';
  import { useBackgroundAdminCheck } from '$lib/composables/connection/useBackgroundAdminCheck.svelte';
  import NavBar from '$lib/components/shared/NavBar.svelte';
  import { setConnectionStatusContext } from '$lib/context/connection-status.context.svelte';
  import {
    connectToHolochain,
    CONNECTION_DEADLINE_MS,
    isHolochainConnected
  } from '$lib/utils/holochain-client.utils';
  import { deriveConnectionStatus } from '$lib/utils/network-status';
  import { runEffect } from '$lib/utils/effect';
  import { getCounterpartRoute } from '$lib/services/navigation.utils';
  import { isAdminShortcut } from '$lib/utils/admin-shortcut';
  import { initializeToast } from '@/lib/utils/toast';
  import ApprovalWatcher from '$lib/components/users/ApprovalWatcher.svelte';
  import { Effect as E, pipe, Schedule, Duration } from 'effect';
  import { paths } from '$lib/paths';
  import { startupProgress, type StartupStepStatus } from '$lib/utils/startup-progress';
  import { retryOnceAfterInitWait } from '$lib/utils/init-wait';

  type Props = {
    children: Snippet;
  };

  const { children } = $props() as Props;

  // Every cross-domain store reaction is routed from one module (store-coordination.ts).
  // It initialises at the top level of this script, which runs before any child component
  // initialises, so a child that emits synchronously in its own `$effect` or `onMount` is
  // routed. (A `$effect` here would run after every child's effects and miss those emits.)
  // The disposer runs when the root layout is torn down.
  onDestroy(initializeCoordination());
  // The domain zomes' signals go to the dev-only event log; nothing reacts to them (#629).
  onDestroy(recordZomeSignals(hc));

  // Background admin status checking
  const backgroundAdminCheck = useBackgroundAdminCheck();
  const agentIsAdministrator = $derived(backgroundAdminCheck.isAdmin);

  // Simple loading state
  let connectionError = $state<string | null>(null);

  // Connection status tracking
  let connectionStatus = $state<
    'disconnected' | 'checking' | 'connected' | 'alone' | 'offline' | 'error'
  >('disconnected');
  let conductorStatus = $state<'connected' | 'disconnected'>('disconnected');
  let peersReachable = $state<number>(0);
  let peersKnown = $state<number | null>(null);
  let lastPingTime = $state<Date | null>(null);
  let pingError = $state<string | null>(null);
  let initializationStatus = $state<'pending' | 'initializing' | 'complete' | 'failed'>('pending');

  // Network information tracking
  let networkSeed = $state<string | null>(null);
  let networkInfo = $state<{ dnaHash: string; roleName: string } | null>(null);

  // Progress tracking. Every read the start-up waits on belongs to a step that shows as
  // running while it happens, so the screen never sits still: the hREA step covers its
  // agents and specifications as well as the service, and the member's profile has its own
  // step (dogfooding, 22 November: a still spinner at 67% for 10 to 15 s read as a hang).
  let initializationSteps = $state<{ name: string; status: StartupStepStatus; message: string }[]>([
    { name: 'Client Connection', status: 'pending', message: 'Waiting to start...' },
    { name: 'hREA Service', status: 'pending', message: 'Waiting to start...' },
    { name: 'Network Verification', status: 'pending', message: 'Waiting to start...' },
    { name: 'Your Profile', status: 'pending', message: 'Waiting to start...' }
  ]);

  let progressPercentage = $derived(startupProgress(initializationSteps));

  function updateStep(stepName: string, status: StartupStepStatus, message: string) {
    const step = initializationSteps.find((s) =>
      s.name.toLowerCase().includes(stepName.toLowerCase())
    );
    if (step) {
      step.status = status;
      step.message = message;
    }
  }

  // Check if current route is admin
  const isAdminRoute = $derived(page.url.pathname.startsWith(paths.admin()));

  storePopup.set({ computePosition, autoUpdate, offset, shift, flip, arrow });

  skeletonInitializeStores();
  const drawerStore = getDrawerStore();

  // Conic gradient stops for loading animation
  const conicStops: ConicStop[] = [
    { color: 'transparent', start: 0, end: 0 },
    { color: 'rgb(var(--color-primary-500))', start: 75, end: 50 }
  ];

  // Initialize toast system
  initializeToast();

  // Set connection status context for child layouts (initial setup)
  setConnectionStatusContext({
    connectionStatus: () => connectionStatus,
    conductorStatus: () => conductorStatus,
    peersReachable: () => peersReachable,
    peersKnown: () => peersKnown,
    lastPingTime: () => lastPingTime,
    pingError: () => pingError,
    adminLoadingStatus: () => {
      // Map admin check state to loading status
      if (backgroundAdminCheck.isChecking) return 'loading';
      if (backgroundAdminCheck.hasError) return 'failed';
      if (backgroundAdminCheck.isReady) return 'loaded';
      return 'pending';
    },
    networkSeed: () => networkSeed,
    networkInfo: () => networkInfo
  });

  /**
   * Plug messaging into the exchange pages and the nav bar (R121, brief H4).
   *
   * **Providers, not components**, because of when each answer is known: `setContext` runs
   * now, while this layout initialises, and whether this network has messaging is read from
   * the DNA a moment later in step 3. Both are read at render time instead, so one plug at
   * init still answers correctly once the DNA has been read, and the pages re-render when
   * it does.
   *
   * `isAbsent` is false until the DNA says otherwise, so a page that renders before step 3
   * shows Go to chat rather than hiding it. A fault leaves it there too, which is the right
   * way round: a chat link that fails is better than a network losing its messaging.
   */
  setReachPerson(() => (messagingPresence.isAbsent ? undefined : GoToChat));
  /**
   * No badge until something has actually been counted.
   *
   * `undefined` means "no badge", and it has to cover both cases honestly: a network
   * without conversations, and the moment before the first load has returned. A zero there
   * would be a claim nobody had checked yet, which is the same mistake as reading a failed
   * check as an answer. An empty thread list is indistinguishable from an unread one, so
   * the first load is what makes a count possible.
   */
  let counted = $state(false);
  setUnreadCount(() => {
    if (messagingPresence.isAbsent || !counted) return undefined;
    return unopenedConversations(messagingStore.threads);
  });
  setShareListing(() => (messagingPresence.isAbsent ? undefined : ShareListing));
  setBackToChat(() => (messagingPresence.isAbsent ? undefined : BackToConversation));
  /**
   * What a proposal puts on the network depends on who can read it, and that is a sentence
   * about conversations, so a network without them says nothing and the formal page renders
   * its link plainly.
   */
  setFirstContact(() => (messagingPresence.isAbsent ? undefined : FirstContactLink));

  /**
   * Keep the plugged-in count fresh, and only while there is messaging to count.
   *
   * This poll was the nav bar's, riding alongside its exchanges refresh. It belongs on this
   * side of the seam now: the nav bar renders a number and owns no messaging timing, and an
   * exchange page renders Go to chat without loading anything itself. Same fifteen seconds
   * as before, and #51 still replaces it with a signal.
   *
   * Skipped entirely on a network without messaging, so an absent network makes no
   * messaging calls at all — which is what makes the absent-mode hand test honest.
   *
   * **The outbox and the signals live here too, for the same reason.** A message held
   * because the other person's devices could not be reached belongs to the member, not
   * to the conversation it was typed in; retried only while that chat was open, it was
   * never sent to anyone they did not go back to. So the retry timer, the browser's
   * online event and the nudge-and-receipt listener are started once, with the poll,
   * and stopped with it.
   */
  useMessagingWhileSignedIn(() => {
    counted = true;
  });

  // Step 1: Connect to Holochain. connectToHolochain waits on the client service's own
  // attempt, which ends by CONNECTION_DEADLINE_MS; this cap sits above it so the layout never
  // reports a failure while a slow attempt (web mode's first-load signing grant) still succeeds.
  const connectToHolochainStep = E.gen(function* () {
    yield* E.sync(() => updateStep('client', 'running', 'Establishing connection...'));

    const connected = yield* pipe(
      E.tryPromise({
        try: () => connectToHolochain(),
        catch: (error) => new Error(`Holochain connection failed: ${error}`)
      }),
      E.retry(
        Schedule.exponential('500 millis').pipe(
          Schedule.intersect(Schedule.recurs(2)) // Max 3 attempts (consistent with ConnectionService)
        )
      ),
      E.timeout(Duration.millis(CONNECTION_DEADLINE_MS + 5_000)),
      E.tap((connected) =>
        connected
          ? E.logInfo('✅ Holochain connection established successfully')
          : E.logWarning('⚠️ Holochain connection returned false')
      ),
      E.tapError((error) => E.logError(`❌ Connection attempt failed: ${error.message}`))
    );

    if (connected) {
      yield* E.sync(() => {
        updateStep('client', 'completed', 'Connected successfully');
        connectionStatus = 'connected';
        lastPingTime = new Date();
      });
    }

    return connected;
  });

  // Step 2: Initialize hREA GraphQL with 15s timeout (non-critical)
  const initializeHreaStep = E.gen(function* () {
    yield* E.sync(() => updateStep('hrea', 'running', 'Initializing hREA GraphQL...'));
    yield* E.logInfo('🔄 [2/4] Starting hREA GraphQL service initialization...');

    // initializeWithRetry swallows its own failures, so whether the service came up is read
    // from the client it leaves behind, not from how the effect ended.
    yield* pipe(
      hreaStore.initializeWithRetry(),
      E.timeout(Duration.seconds(15)),
      E.tapError((error) => E.logWarning(`⚠️ [2/4] hREA initialization retry failed: ${error}`)),
      E.catchAll((error) => E.logError(`❌ [2/4] hREA initialization failed: ${error}`))
    );

    // Bootstrap hREA lookup state at boot so member flows do not depend on an
    // admin screen visit to populate agents and resource specifications. On a new
    // network this read takes seconds, so the step stays running until it is done.
    yield* E.sync(() => updateStep('hrea', 'running', 'Loading members and categories...'));
    yield* pipe(
      E.all([hreaStore.getAllAgents(), hreaStore.getAllResourceSpecifications()]),
      E.tap(() => E.logInfo('hREA bootstrap: agents and resource specifications loaded')),
      E.catchAll((error) => E.logWarning(`hREA bootstrap load failed: ${error}`))
    );
    // Read after the bootstrap, which starts the service again if it is not up yet.
    const ready = hreaStore.apolloClient !== null;
    yield* ready
      ? E.logInfo('✅ [2/4] hREA service initialized successfully')
      : E.logWarning('⚠️ [2/4] hREA service did not start');
    yield* E.sync(() =>
      ready
        ? updateStep('hrea', 'completed', 'hREA service ready')
        : updateStep('hrea', 'skipped', 'Skipped due to error (non-critical)')
    );
  });

  // Step 3: Fetch network seed and network info for verification (non-critical)
  const verifyNetworkStep = pipe(
    E.gen(function* () {
      yield* E.sync(() => updateStep('network', 'running', 'Verifying network configuration...'));
      yield* E.logInfo('🔄 [3/4] Verifying network configuration...');

      // On a new install the DNA's first `init()` can keep these reads waiting past the
      // conductor's 30 seconds; it is nearly done by then, so each read tries once more.
      const stillStarting = () =>
        updateStep('network', 'running', 'Still starting up, checking again...');

      const seed = yield* E.tryPromise({
        try: () => retryOnceAfterInitWait(() => hc.getNetworkSeed(), stillStarting),
        catch: (error) => new Error(`Failed to get network seed: ${error}`)
      });
      networkSeed = seed;

      const info = yield* E.tryPromise({
        try: () => retryOnceAfterInitWait(() => hc.getNetworkInfo(), stillStarting),
        catch: (error) => new Error(`Failed to get network info: ${error}`)
      });
      networkInfo = info;

      /**
       * Tell the presence module what this network is (H2, R121).
       *
       * Whether messaging exists here was chosen at genesis and is fixed for the life of
       * the DNA, so this is the only place that has to say it: one read, no re-asking, no
       * timing of its own. If this step fails, `catchAll` below marks it skipped and
       * nothing is handed over — presence stays "not read yet", which reads as present,
       * because a fault is not absence.
       */
      yield* E.sync(() => messagingPresence.read(info.integrityZomeNames));

      yield* E.logInfo(`🌐 [3/4] Network Seed: ${networkSeed}`);
      console.log(`🌐 NETWORK SEED VERIFICATION: ${networkSeed}`);
      console.log(`🌐 DNA Hash: ${networkInfo?.dnaHash}`);
      console.log(`🌐 Role Name: ${networkInfo?.roleName}`);
      console.log(
        `ℹ️  Users can verify they're on the same network by comparing this network seed`
      );

      updateStep('network', 'completed', 'Network verified');
    }),
    E.catchAll((error) => {
      console.warn(`⚠️ Could not verify network seed: ${error}`);
      updateStep('network', 'skipped', 'Network verification failed (non-critical)');
      return E.logWarning(`⚠️ [3/4] Network seed verification failed: ${error}`);
    })
  );

  // Step 4: Load user data (non-critical)
  const loadUserDataStep = pipe(
    E.gen(function* () {
      yield* E.sync(() => updateStep('profile', 'running', 'Loading your profile...'));
      yield* E.logInfo('🔄 [4/4] Loading user data...');
      const user = yield* usersStore.refreshCurrentUser();
      yield* E.logInfo(`✅ [4/4] User data loaded successfully: ${user?.nickname || 'null'}`);
      return user ? 'Profile loaded' : 'No profile yet';
    }),
    E.catchAll((error) => {
      updateStep('profile', 'skipped', 'Profile not loaded (non-critical)');
      // Don't fail the entire initialization, but ensure user store is in a consistent state
      return pipe(E.logWarning(`⚠️ [4/4] User data loading failed: ${error}`), E.as(null));
    })
  );

  // Main initialization orchestrator
  const initializeApp = E.gen(function* () {
    yield* E.logInfo('🚀 Starting Effect-first application initialization...');
    yield* E.logInfo(
      '📋 Initialization sequence: [1/4] Holochain Connection → [2/4] hREA Service → [3/4] Network Verification → [4/4] User Data'
    );

    // Update state through Effect with logging
    yield* E.sync(() => {
      initializationStatus = 'initializing';
      connectionStatus = 'checking';
    });
    yield* E.logInfo('🔄 Application state set to initializing');

    const connected = yield* connectToHolochainStep;

    if (connected) {
      yield* E.logInfo('✅ Holochain connected successfully');

      yield* initializeHreaStep;
      yield* verifyNetworkStep;
      const profileLoaded = yield* loadUserDataStep;

      // Initialize Weave store (fetch Moss profile, convert avatar, etc.). Part of the
      // profile step, which stays running through it: in Moss it is one more network read.
      if (weaveStore.isWeaveContext) {
        yield* E.sync(() => updateStep('profile', 'running', 'Loading your Moss profile...'));
        yield* pipe(
          E.tryPromise({
            try: async () => {
              const appInfo = await hc.getAppInfo();
              if (appInfo?.agent_pub_key) {
                await weaveStore.initialize(appInfo.agent_pub_key as AgentPubKey);
              }
            },
            catch: (error) => new Error(`Weave initialization failed: ${error}`)
          }),
          E.tap(() => E.logInfo('✅ Weave store initialized')),
          E.catchAll((error) => {
            console.warn(`⚠️ Weave initialization failed (non-critical): ${error}`);
            return E.void;
          })
        );
      }

      yield* E.sync(() =>
        profileLoaded
          ? updateStep('profile', 'completed', profileLoaded)
          : updateStep('profile', 'skipped', 'Profile not loaded (non-critical)')
      );

      // Set loading to false after progress display
      yield* E.sleep('500 millis');
      yield* E.sync(() => {
        initializationStatus = 'complete'; // Ensure proper completion
      });

      yield* E.logInfo('✅ Application initialization completed successfully');
    } else {
      yield* E.logError('❌ Failed to connect to Holochain');
      yield* E.sync(() => {
        updateStep('client', 'failed', 'Connection failed');
        connectionStatus = 'error';
        connectionError = 'Failed to connect to Holochain. Please refresh the page.';
        initializationStatus = 'failed';
      });
    }
  });

  // Wrapper function to run the Effect and handle top-level errors
  async function initializeAsync() {
    try {
      await runEffect(initializeApp);
    } catch (error) {
      console.error('❌ Application initialization failed:', error);
      updateStep('client', 'failed', `Initialization failed: ${error}`);
      connectionStatus = 'error';
      connectionError = 'Initialization failed. Please refresh the page.';
      initializationStatus = 'failed';
    }
  }

  // Effect-based keyboard event handling.
  // Navigates between the current page and its admin/public counterpart per #55.
  // Falls back to /admin or / when the current page has no specific counterpart.
  const handleAdminNavigation = pipe(
    E.sync(() => {
      const target = getCounterpartRoute(page.url.pathname, page.url.search);
      goto(target);
    }),
    E.catchAll((error) => E.logError(`❌ Admin navigation failed: ${error}`))
  );

  async function handleKeyboardEvent(event: KeyboardEvent) {
    // Alt+A - Toggle admin panel (for existing admins), never while typing (#206)
    if (agentIsAdministrator && isAdminShortcut(event)) {
      event.preventDefault();
      await runEffect(handleAdminNavigation);
    }
  }

  onMount(async () => {
    // Initialize Weave hot-reload for dev mode (no-op in production webhapp)
    // This sets up window.__WEAVE_API__ which isWeaveContext() checks.
    // MUST run before Weave context detection.
    try {
      await initializeHotReload();
    } catch {
      // Expected to fail in non-Weave environments and production webhapps
    }

    // Now detect Weave context AFTER hot-reload has set up the environment
    weaveStore.detectWeaveContext();

    // Log helpful information about network seed verification
    console.log(`🔍 Network Verification Tips:`);
    console.log(`• The network seed will be displayed during initialization`);
    console.log(`• Compare network seeds with other users to verify you're on the same network`);
    console.log(`• Network seed: ${networkSeed || 'Will be shown during initialization...'}`);

    initializeAsync();
  });

  // Conductor liveness: the websocket between this UI and its conductor.
  // It does not change when the internet goes away, since the conductor is
  // on localhost. This gates the app; network state only informs the indicator.
  $effect(() => {
    conductorStatus = isHolochainConnected() ? 'connected' : 'disconnected';
  });

  // Network reachability: what the conductor can see of other peers.
  // This is what users mean by Connected. Polled, since nothing pushes it.
  async function pollNetworkStatus() {
    if (!isHolochainConnected()) {
      connectionStatus = 'disconnected';
      return;
    }
    try {
      const status = await hc.getNetworkPeerStatus();
      peersReachable = status.reachable;
      peersKnown = status.known;
      connectionStatus = deriveConnectionStatus({
        online: navigator.onLine,
        reachable: status.reachable
      });
      lastPingTime = new Date();
      pingError = null;
    } catch (error) {
      pingError = error instanceof Error ? error.message : String(error);
      connectionStatus = 'error';
    }
  }

  // Skipped in Weave, where Moss shows network state in its own frame.
  $effect(() => {
    if (weaveStore.isWeaveContext) {
      connectionStatus = conductorStatus;
      return;
    }
    pollNetworkStatus();
    const interval = setInterval(pollNetworkStatus, 15000);
    // The OS tells us straight away when the network comes or goes.
    window.addEventListener('online', pollNetworkStatus);
    window.addEventListener('offline', pollNetworkStatus);
    return () => {
      clearInterval(interval);
      window.removeEventListener('online', pollNetworkStatus);
      window.removeEventListener('offline', pollNetworkStatus);
    };
  });
</script>

<svelte:window onkeydown={handleKeyboardEvent} />

{#if conductorStatus !== 'connected' || initializationStatus === 'initializing'}
  <div class="flex min-h-screen flex-col items-center justify-center space-y-6 p-8">
    <div class="text-center">
      {#if initializationStatus === 'initializing'}
        <h2 class="mb-2 text-2xl font-semibold">Initializing Application Runtime</h2>
        <p class="text-surface-600 dark:text-surface-400">
          Setting up core services and your profile. Admin features load in the background.
        </p>
      {:else}
        <h2 class="mb-2 text-2xl font-semibold">Connecting to Holochain Network</h2>
        <p class="text-surface-600 dark:text-surface-400">Establishing secure connection...</p>
      {/if}
    </div>

    <!-- Progress indicator -->
    {#if initializationStatus === 'initializing'}
      <div class="w-full max-w-md">
        <!-- Progress bar -->
        <div class="mb-4">
          <div class="mb-1 flex justify-between text-sm text-surface-500 dark:text-surface-400">
            <span>Progress</span>
            <span>{progressPercentage}%</span>
          </div>
          <div class="h-2 w-full rounded-full bg-surface-300 dark:bg-surface-700">
            <div
              class="h-2 rounded-full bg-primary-500 transition-all duration-300 ease-out"
              style="width: {progressPercentage}%"
            ></div>
          </div>
        </div>

        <!-- Initialization steps -->
        <div class="space-y-3 text-left">
          {#each initializationSteps as step}
            <div
              class="flex items-center space-x-3 rounded-lg bg-surface-100 p-3 dark:bg-surface-800"
            >
              <!-- Status icon -->
              <div class="flex-shrink-0">
                {#if step.status === 'completed'}
                  <svg class="h-5 w-5 text-success-500" fill="currentColor" viewBox="0 0 20 20">
                    <path
                      fill-rule="evenodd"
                      d="M10 18a8 8 0 100-16 8 8 0 000 16zm3.707-9.293a1 1 0 00-1.414-1.414L9 10.586 7.707 9.293a1 1 0 00-1.414 1.414l2 2a1 1 0 001.414 0l4-4z"
                      clip-rule="evenodd"
                    ></path>
                  </svg>
                {:else if step.status === 'running'}
                  <svg
                    class="h-5 w-5 animate-spin text-primary-500"
                    fill="none"
                    viewBox="0 0 24 24"
                  >
                    <circle
                      class="opacity-25"
                      cx="12"
                      cy="12"
                      r="10"
                      stroke="currentColor"
                      stroke-width="4"
                    ></circle>
                    <path
                      class="opacity-75"
                      fill="currentColor"
                      d="m4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                    ></path>
                  </svg>
                {:else if step.status === 'failed'}
                  <svg class="h-5 w-5 text-error-500" fill="currentColor" viewBox="0 0 20 20">
                    <path
                      fill-rule="evenodd"
                      d="M10 18a8 8 0 100-16 8 8 0 000 16zM8.707 7.293a1 1 0 00-1.414 1.414L8.586 10l-1.293 1.293a1 1 0 101.414 1.414L10 11.414l1.293 1.293a1 1 0 001.414-1.414L11.414 10l1.293-1.293a1 1 0 00-1.414-1.414L10 8.586 8.707 7.293z"
                      clip-rule="evenodd"
                    ></path>
                  </svg>
                {:else if step.status === 'skipped'}
                  <svg class="h-5 w-5 text-warning-500" fill="currentColor" viewBox="0 0 20 20">
                    <path
                      fill-rule="evenodd"
                      d="M8.257 3.099c.765-1.36 2.722-1.36 3.486 0l5.58 9.92c.75 1.334-.213 2.98-1.742 2.98H4.42c-1.53 0-2.493-1.646-1.743-2.98l5.58-9.92zM11 13a1 1 0 11-2 0 1 1 0 012 0zm-1-8a1 1 0 00-1 1v3a1 1 0 002 0V6a1 1 0 00-1-1z"
                      clip-rule="evenodd"
                    ></path>
                  </svg>
                {:else}
                  <div
                    class="h-5 w-5 rounded-full border-2 border-surface-400 dark:border-surface-500"
                  ></div>
                {/if}
              </div>

              <!-- Step info -->
              <div class="min-w-0 flex-1">
                <div class="flex items-center justify-between">
                  <h4 class="text-sm font-medium text-surface-900 dark:text-surface-100">
                    {step.name}
                  </h4>
                  <span class="text-xs capitalize text-surface-500 dark:text-surface-400">
                    {step.status === 'running' ? 'In Progress' : step.status}
                  </span>
                </div>
                {#if step.message}
                  <p class="mt-1 truncate text-xs text-surface-600 dark:text-surface-400">
                    {step.message}
                  </p>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      </div>
    {:else}
      <!-- ConicGradient loading animation -->
      <ConicGradient stops={conicStops} spin>Loading</ConicGradient>
    {/if}

    {#if connectionError}
      <div class="max-w-md text-center">
        <div class="rounded-lg bg-error-100 p-4 dark:bg-error-900">
          <p class="text-error-800 dark:text-error-200">{connectionError}</p>
          <button
            onclick={() => window.location.reload()}
            class="mt-2 rounded bg-error-500 px-4 py-2 text-white hover:bg-error-600"
          >
            Refresh Page
          </button>
        </div>
      </div>
    {:else}
      <div class="max-w-md text-center text-sm text-surface-500 dark:text-surface-400">
        {#if initializationStatus === 'failed'}
          <p class="text-warning-400">⚠️ Initialization encountered issues.</p>
        {:else if initializationStatus === 'initializing'}
          <p>The first start can take up to a minute.</p>
        {:else}
          <p>
            If this takes longer than usual, try restarting the application from the system tray.
          </p>
        {/if}
      </div>
    {/if}
  </div>
{:else if isAdminRoute}
  <!-- Admin routes use their own layout -->
  {@render children()}
{:else}
  <!-- Main app routes with navigation -->
  <div class="grid min-h-screen grid-rows-[auto_1fr]">
    <!-- The bar stays pinned to the top while the page scrolls under it, as in the design
         system and the admin area. -->
    <div class="sticky top-0 z-30">
      <NavBar {connectionStatus} {lastPingTime} {pingError} {networkSeed} {networkInfo} />
    </div>
    <!-- Pages start at the top. Centring a page shorter than the window floated each one at
         a different height, and moved it when its content changed (Sam's walk, 20 November:
         My Listings' views, the Community pages). -->
    <main class="flex flex-col items-center py-10">
      {@render children()}
    </main>
  </div>

  <!-- Toast Container -->
  <Toast />

  <!-- Modal Container -->
  <Modal />

  <!-- Shows the approval modal when a pending member is accepted (#329) -->
  <ApprovalWatcher />

  <!-- Drawer Container -->
  <Drawer>
    {#if $drawerStore.id === 'menu-drawer'}
      <MenuDrawer />
    {/if}
  </Drawer>
{/if}
