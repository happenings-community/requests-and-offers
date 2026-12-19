<script lang="ts">
  import { goto } from '$app/navigation';
  import usersStore from '$lib/stores/users.store.svelte';
  import { canBrowseFor } from '$lib/utils/profile-access';
  import type { Snippet } from 'svelte';
  import { paths } from '$lib/paths';
  import { getModalStore } from '@skeletonlabs/skeleton';
  import ContactAdminsModal from '$lib/components/users/ContactAdminsModal.svelte';
  import ProfileUnreadNotice from '$lib/components/users/ProfileUnreadNotice.svelte';
  import { headingFor, isBlockedState, lineFor, statusLabel } from '$lib/utils/profile-status';
  import administrationStore from '$lib/stores/administration.store.svelte';
  import { pendingWall } from '$lib/utils/progenitor-hint';
  import { pageTitle } from '$lib/utils/page-title';

  type Props = {
    children: Snippet;
    allowBrowsing?: boolean;
    allowCreating?: boolean;
    title?: string;
    description?: string;
    /** What the page blocks, as a verb phrase ("create requests"), for a member whose profile is not accepted. */
    blockedAction?: string;
    showProfileActions?: boolean;
    redirectToProfile?: boolean;
  };

  const {
    children,
    allowBrowsing = true,
    allowCreating = false,
    title = 'Profile Required',
    description = 'A user profile is required to access this feature.',
    blockedAction = 'use this feature',
    showProfileActions = true,
    redirectToProfile = false
  }: Props = $props();

  // ========================================================================
  // TIMEOUT PROTECTION AND ERROR FALLBACKS
  // ========================================================================

  let hasTimedOut = $state(false);
  let timeoutTimer: ReturnType<typeof setTimeout> | null = null;

  // Set a timeout to prevent infinite loading states
  $effect(() => {
    const currentState = profileState().state;

    if (currentState === 'loading') {
      hasTimedOut = false;
      // Clear any existing timer
      if (timeoutTimer) {
        clearTimeout(timeoutTimer);
      }

      // Set timeout for 5 seconds (reduced from 10)
      timeoutTimer = setTimeout(() => {
        console.warn('⚠️ [ProfileGuard] Loading state timeout reached after 5 seconds');
        hasTimedOut = true;
      }, 5000);
    } else {
      // Clear timer when not loading
      if (timeoutTimer) {
        clearTimeout(timeoutTimer);
        timeoutTimer = null;
      }
    }
  });

  // Enhanced derived profile state with timeout and error handling
  const profileState = $derived(() => {
    const { currentUser, loading, error, profileRead } = usersStore;

    // The profile could not be read. First, because `error` and `loading` belong
    // to every read in the store: the next one to succeed clears the error, and this member
    // was then told they had no profile. Holds through the retries, so the wall stays put.
    if (!currentUser && profileRead === 'failed') {
      return { state: 'unreachable', message: '', user: null };
    }

    // Handle timeout scenario - most aggressive fallback
    if (hasTimedOut) {
      console.warn('⚠️ [ProfileGuard] Timeout fallback activated');
      // If timeout and we have user data, use it. Otherwise, allow browsing as unknown.
      if (currentUser) {
        return {
          state: currentUser.status?.status_type || 'unknown',
          message: 'Profile check timed out. Using cached data.',
          user: currentUser
        };
      } else {
        return {
          state: 'unknown',
          message: 'Unable to verify profile status due to timeout. You can continue browsing.',
          user: null
        };
      }
    }

    // Handle store errors
    if (error) {
      console.error('❌ [ProfileGuard] Store error:', error);
      // If error but we have user data, use it with error state
      if (currentUser) {
        return {
          state: 'error',
          message:
            'There was an error checking your profile status, but you can continue browsing.',
          user: currentUser
        };
      } else {
        return {
          state: 'error',
          message:
            'There was an error checking your profile status. Please try refreshing the page.',
          user: null
        };
      }
    }

    // Handle loading state with fallback
    if (loading) {
      // If we have a current user even when loading, use their status immediately
      if (currentUser) {
        console.log('🔄 [ProfileGuard] Loading but have user data, using it immediately');
        return {
          state: currentUser.status?.status_type || 'unknown',
          message: 'Profile check in progress...',
          user: currentUser
        };
      }
      return { state: 'loading', message: 'Checking profile status...', user: null };
    }

    // Handle missing user
    if (!currentUser) {
      if (profileRead !== 'absent') return { state: 'unreachable', message: '', user: null };
      return {
        state: 'missing',
        message: 'You need to create a profile to participate in the community.',
        user: null
      };
    }

    // Handle user status
    const status = currentUser.status?.status_type;

    switch (status) {
      case 'pending':
        return {
          state: 'pending',
          message: 'Your profile is pending approval from administrators.',
          user: currentUser
        };
      case 'accepted':
        return {
          state: 'accepted',
          message: 'Your profile is active and approved.',
          user: currentUser
        };
      case 'rejected':
        return {
          state: 'rejected',
          message: 'Your profile has been rejected. Please contact administrators.',
          user: currentUser
        };
      case 'suspended temporarily':
        return {
          state: 'suspended_temporarily',
          message: 'Your profile has been temporarily suspended.',
          user: currentUser
        };
      case 'suspended indefinitely':
        return {
          state: 'suspended_indefinitely',
          message: 'Your profile has been permanently suspended.',
          user: currentUser
        };
      default:
        return {
          state: 'unknown',
          message: 'Profile status is unknown. Please contact administrators.',
          user: currentUser
        };
    }
  });

  // Check if current action is allowed based on profile state
  // Accepted members only; pending is blocked like rejected (#335). Error and
  // unknown still browse as a fallback, so a fault never locks out a member.
  const canBrowse = $derived(() => allowBrowsing && canBrowseFor(profileState().state));

  const canCreate = $derived(() => {
    if (!allowCreating) return false;
    return profileState().state === 'accepted';
  });

  // A pending member who is an administrator (the first one, usually) accepts their own
  // membership; they are not told to wait for, or contact, the administrators (F14).
  const pending = $derived(pendingWall(administrationStore.agentIsAdministrator, blockedAction));

  // Actions based on profile state
  const primaryAction = $derived(() => {
    const state = profileState().state;

    switch (state) {
      case 'missing':
        return {
          label: 'Create Profile',
          href: paths.myProfileCreate(),
          variant: 'variant-filled-primary'
        };
      // These open the administrators' contact details (#331); the routes they
      // used to point at (/support, /help) do not exist.
      case 'pending':
        return { ...pending.action, variant: 'variant-filled-warning' };
      case 'rejected':
        return {
          label: 'Contact the administrators',
          href: null,
          variant: 'variant-filled-error'
        };
      case 'suspended_temporarily':
      case 'suspended_indefinitely':
      case 'unknown':
        return {
          label: 'Contact the administrators',
          href: null,
          variant: 'variant-filled-tertiary'
        };
      case 'error':
        return {
          label: 'Refresh Page',
          href: null, // Will trigger page reload
          variant: 'variant-filled-primary'
        };
      default:
        return null;
    }
  });

  const secondaryAction = $derived(() => {
    const state = profileState().state;

    // Not offered to a member without a profile: the community pages are
    // members only (#335), so the link would only lead back here.
    if (state === 'unknown') {
      return {
        label: 'Browse Community',
        href: paths.users(),
        variant: 'variant-soft'
      };
    }

    return null;
  });

  const modalStore = getModalStore();

  // The state as a BlockedState when the member has a profile that is not accepted,
  // so the template can hand it to the typed wording helpers (#331 follow-up).
  const blockedState = $derived(() => {
    const state = profileState().state;
    return isBlockedState(state) ? state : null;
  });

  function handlePrimaryAction() {
    const action = primaryAction();
    if (action?.href) {
      goto(action.href);
    } else if (profileState().state === 'error') {
      // Handle page reload for error states
      window.location.reload();
    } else {
      modalStore.trigger({ type: 'component', component: { ref: ContactAdminsModal } });
    }
  }

  function handleSecondaryAction() {
    const action = secondaryAction();
    if (action?.href) {
      goto(action.href);
    }
  }

  // Auto-redirect if enabled and profile is missing
  $effect(() => {
    if (redirectToProfile && profileState().state === 'missing') {
      goto(paths.myProfileCreate());
    }
  });
</script>

<!-- The wall stands in for the page, so the page's own title never renders: without this
     the tab kept the previous page's (final alpha 2 dogfooding, F5). -->
<svelte:head>
  {#if profileState().state !== 'loading' && !canCreate() && !canBrowse()}
    <title>{pageTitle(blockedState() ? headingFor(blockedState()!) : title)}</title>
  {/if}
</svelte:head>

{#if profileState().state === 'loading'}
  <div class="flex h-64 items-center justify-center">
    <span class="loading loading-spinner text-primary"></span>
    <p class="ml-4">{profileState().message}</p>
  </div>
{:else if canCreate()}
  <!-- Full access - user can create and browse -->
  {@render children()}
{:else if canBrowse()}
  <!-- Browse-only access - show content with restricted features -->
  {@render children()}
{:else if profileState().state === 'unreachable'}
  <ProfileUnreadNotice />
{:else}
  <!-- No access - show blocking message -->
  <div class="container mx-auto p-4">
    <div class="card variant-soft-warning mx-auto max-w-2xl p-8 text-center">
      <div class="mb-6">
        {#if profileState().state === 'missing'}
          <svg
            xmlns="http://www.w3.org/2000/svg"
            fill="none"
            viewBox="0 0 24 24"
            class="stroke-info-500 mx-auto mb-4 h-16 w-16"
          >
            <path
              stroke-linecap="round"
              stroke-linejoin="round"
              stroke-width="1.5"
              d="M18 9v3m0 0v3m0-3h3m-3 0h-3m-2-5a4 4 0 11-8 0 4 4 0 018 0zM3 20a6 6 0 0112 0v1H3v-1z"
            />
          </svg>
        {:else if profileState().state === 'pending'}
          <svg
            xmlns="http://www.w3.org/2000/svg"
            fill="none"
            viewBox="0 0 24 24"
            class="mx-auto mb-4 h-16 w-16 stroke-warning-500"
          >
            <path
              stroke-linecap="round"
              stroke-linejoin="round"
              stroke-width="1.5"
              d="M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z"
            />
          </svg>
        {:else if profileState().state === 'error'}
          <svg
            xmlns="http://www.w3.org/2000/svg"
            fill="none"
            viewBox="0 0 24 24"
            class="mx-auto mb-4 h-16 w-16 stroke-error-500"
          >
            <path
              stroke-linecap="round"
              stroke-linejoin="round"
              stroke-width="1.5"
              d="M9 12h6m-6 4h6m2 5H7a2 2 0 01-2-2V5a2 2 0 012-2h5.586a1 1 0 01.707.293l5.414 5.414a1 1 0 01.293.707V19a2 2 0 01-2 2z"
            />
          </svg>
        {:else}
          <svg
            xmlns="http://www.w3.org/2000/svg"
            fill="none"
            viewBox="0 0 24 24"
            class="mx-auto mb-4 h-16 w-16 stroke-error-500"
          >
            <path
              stroke-linecap="round"
              stroke-linejoin="round"
              stroke-width="1.5"
              d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-2.5L13.732 4c-.77-.833-1.964-.833-2.732 0L4.082 16.5c-.77.833.192 2.5 1.732 2.5z"
            />
          </svg>
        {/if}
      </div>

      <!-- A member with a profile is told about their status, not about a missing profile (#331) -->
      {#if blockedState()}
        <h1 class="h1 mb-4">{headingFor(blockedState()!)}</h1>
      {:else}
        <h1 class="h1 mb-4">{title}</h1>
      {/if}

      <div class="space-y-4 text-surface-600">
        {#if blockedState()}
          <p class="text-lg">
            {blockedState() === 'pending'
              ? pending.line
              : lineFor(
                  blockedState()!,
                  blockedAction,
                  profileState().user?.status?.suspended_until
                )}
          </p>
        {:else}
          <p class="text-lg">{description}</p>
          <p class="text-base">{profileState().message}</p>
        {/if}

        {#if profileState().state === 'missing'}
          <div class="bg-surface-100-800-token rounded-lg p-4">
            <h3 class="text-info-600 h4 mb-2">Why create a profile?</h3>
            <p class="text-sm">Creating a profile allows you to:</p>
            <ul class="mt-2 text-left text-sm">
              <li>• Create and manage requests and offers</li>
              <li>• Join organizations and communities</li>
              <li>• Build your reputation in the network</li>
              <li>• Connect with other community members</li>
            </ul>
          </div>
        {:else if profileState().state === 'pending' && profileState().user?.status?.reason}
          <!-- An administrator asked for more information (#331) -->
          <div
            class="bg-surface-100-800-token rounded-lg border-l-4 border-warning-500 p-4 text-left"
          >
            <h3 class="h4 mb-2 text-warning-600">
              An administrator has asked for more information
            </h3>
            <p class="text-sm">{profileState().user?.status?.reason}</p>
            <p class="mt-2 text-sm">
              Answer by editing your profile.
              <a href="/user/edit" class="anchor">Edit your profile</a>
            </p>
          </div>
        {:else if profileState().state === 'pending'}
          <div class="bg-surface-100-800-token rounded-lg p-4">
            <h3 class="h4 mb-2 text-warning-600">What happens next?</h3>
            <p class="text-sm">{pending.next}</p>
          </div>
        {:else if profileState().state === 'error'}
          <div class="bg-surface-100-800-token rounded-lg p-4">
            <h3 class="h4 mb-2 text-error-600">Connection Issue Detected</h3>
            <p class="text-sm">
              We're having trouble checking your profile status. This could be due to:
            </p>
            <ul class="mt-2 text-left text-sm">
              <li>• Network connectivity issues</li>
              <li>• Temporary server problems</li>
              <li>• Browser compatibility issues</li>
            </ul>
            <p class="mt-2 text-sm">
              Try refreshing the page, or check your internet connection if the problem persists.
            </p>
          </div>
        {:else if ['rejected', 'suspended_temporarily', 'suspended_indefinitely'].includes(profileState().state)}
          <div class="bg-surface-100-800-token rounded-lg p-4">
            {#if profileState().user?.status?.reason}
              <p class="mb-3 text-sm">
                <strong>Reason given:</strong>
                {profileState().user?.status?.reason}
              </p>
            {/if}
            <h3 class="h4 mb-2 text-error-600">Need assistance?</h3>
            <p class="text-sm">
              If you believe this is an error or need clarification about your profile status,
              contact the administrators.
            </p>
          </div>
        {/if}
      </div>

      {#if showProfileActions}
        <div class="mt-8 flex flex-col justify-center gap-4 sm:flex-row">
          {#if primaryAction()}
            {#if primaryAction()?.href}
              <a href={primaryAction()?.href} class="{primaryAction()?.variant} btn">
                {primaryAction()?.label}
              </a>
            {:else}
              <button class="{primaryAction()?.variant} btn" onclick={handlePrimaryAction}>
                {primaryAction()?.label}
              </button>
            {/if}
          {/if}

          {#if secondaryAction()}
            {#if secondaryAction()?.href}
              <a href={secondaryAction()?.href} class="{secondaryAction()?.variant} btn">
                {secondaryAction()?.label}
              </a>
            {:else}
              <button class="{secondaryAction()?.variant} btn" onclick={handleSecondaryAction}>
                {secondaryAction()?.label}
              </button>
            {/if}
          {/if}
        </div>
      {/if}

      <!-- Show user info if profile exists -->
      {#if profileState().user}
        <div class="mt-6 border-t pt-6">
          <p class="text-sm text-surface-500">
            <strong>Profile:</strong>
            {profileState().user?.name || 'Unnamed User'}
            {#if profileState().user?.nickname}
              ({profileState().user?.nickname})
            {/if}
          </p>
          <p class="text-sm text-surface-500">
            <strong>Status:</strong>
            {statusLabel(profileState().user?.status?.status_type)}
          </p>
        </div>
      {/if}
    </div>
  </div>
{/if}
