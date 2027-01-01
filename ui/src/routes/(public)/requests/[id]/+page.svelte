<script lang="ts">
  import { pageTitle } from '$lib/utils/page-title';
  import { timeframeLabel } from '$lib/utils/timeframe';
  import { estimateLabel, hasEstimate } from '$lib/utils/estimate';
  import BackButton from '$lib/components/shared/BackButton.svelte';
  import { termsState, TERMS_LOADING, TERMS_FAILED } from '$lib/utils/listing-terms';
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { getModalStore, getToastStore, type ModalComponent } from '@skeletonlabs/skeleton';
  import PromptModal from '$lib/components/shared/dialogs/PromptModal.svelte';
  import { listingStatusPrompt, reasonFrom } from '$lib/utils/listing-removal';
  import ExternalLink from '$lib/components/shared/ExternalLink.svelte';
  import { decodeHashFromBase64, encodeHashToBase64 } from '@holochain/client';
  import { formatDate, getUserPictureUrl, getOrganizationLogoUrl } from '$lib/utils';
  import usersStore from '$lib/stores/users.store.svelte';
  import organizationsStore from '$lib/stores/organizations.store.svelte';
  import requestsStore from '$lib/stores/requests.store.svelte';
  import MediumOfExchangeTag from '$lib/components/mediums-of-exchange/MediumOfExchangeTag.svelte';
  import ServiceTypeTag from '$lib/components/service-types/ServiceTypeTag.svelte';
  import { isUserApproved } from '$lib/utils';
  import type { UIRequest, UIUser, UIOrganization } from '$lib/types/ui';
  import { ListingStatus, TimePreferenceHelpers } from '$lib/types/holochain';
  import { runEffect } from '$lib/utils/effect';
  import { useConnectionGuard } from '$lib/composables/connection/useConnectionGuard';
  import { useAdminStatusGuard } from '$lib/composables/connection/useAdminStatusGuard.svelte';
  import ListingInterest from '$lib/components/exchanges/ListingInterest.svelte';
  import { listingRetirementNotice } from '$lib/composables/domain/catalogue/useRetirement.svelte';
  import MarkdownRenderer from '$lib/components/shared/MarkdownRenderer.svelte';
  import { stripMarkdown } from '$lib/utils/markdown';
  import { paths } from '$lib/paths';
  import { formatUserName } from '$lib/schemas/users.schemas';

  const toastStore = getToastStore();
  const modalStore = getModalStore();
  const promptModal: ModalComponent = { ref: PromptModal };

  // Get request ID from route params
  const requestId = $derived(page.params.id);
  const requestHash = $derived(() => {
    try {
      return requestId ? decodeHashFromBase64(requestId) : null;
    } catch {
      return null;
    }
  });

  // State
  let request: UIRequest | null = $state(null);
  let creator: UIUser | null = $state(null);
  let organization: UIOrganization | null = $state(null);
  let isLoading = $state(true);
  let error: string | null = $state(null);

  // Get current user and admin status (with guard for reliable detection)
  const { currentUser } = $derived(usersStore);
  const adminStatusGuard = useAdminStatusGuard();
  const agentIsAdministrator = $derived(adminStatusGuard.agentIsAdministrator);

  // Permission checks

  /** Whether the current user posted this request: their removal needs no reason. */
  const isCreator = $derived.by(() =>
    Boolean(
      request?.creator &&
        currentUser?.original_action_hash &&
        request.creator.toString() === currentUser.original_action_hash.toString()
    )
  );

  /**
   * Who may remove it (ruling 51): its creator; an administrator; or, for an
   * organisation's request, its coordinators. Validation holds the same rule.
   */
  const canDelete = $derived.by(() => {
    if (!request || !currentUser?.original_action_hash) return false;
    if (isCreator || agentIsAdministrator) return true;
    if (request.organization && organization?.coordinators) {
      return organization.coordinators.some(
        (coord) => coord.toString() === currentUser.original_action_hash?.toString()
      );
    }
    return false;
  });

  /**
   * Who may edit it: the same people as may remove it (ruling 51's may_edit), and
   * only while it is active. A removed listing takes nothing but a restore, so it
   * offers neither Edit nor Remove; an archived one may be removed but not edited.
   */
  const canEdit = $derived.by(() => canDelete && request?.status === ListingStatus.Active);

  /**
   * Told to the request's author when its service type, or a medium it names, has been
   * retired (Sam, 31 December): it takes no new proposals, and they are given 14 days to
   * archive it. Read only for the author, and only while it is active.
   */
  let retirementNotice: string | null = $state(null);
  $effect(() => {
    const listing = request;
    retirementNotice = null;
    if (!listing || !isCreator || listing.status !== ListingStatus.Active) return;
    let current = true;
    listingRetirementNotice(listing.service_type_hash, listing.medium_of_exchange_hashes ?? [])
      .then((notice) => {
        if (current) retirementNotice = notice;
      })
      .catch((err) =>
        console.warn('Could not read whether this request names a retired item:', err)
      );
    return () => {
      current = false;
    };
  });
  const canRemove = $derived.by(
    () => (canDelete || agentIsAdministrator) && request?.status !== ListingStatus.Removed
  );

  // Image URLs
  const creatorPictureUrl = $derived.by(() => (creator ? getUserPictureUrl(creator) : null));
  const organizationLogoUrl = $derived.by(() =>
    organization ? getOrganizationLogoUrl(organization) : null
  );

  // Format dates
  const createdAt = $derived(() => {
    if (!request?.created_at) return 'Unknown';
    try {
      return formatDate(new Date(Number(request.created_at)));
    } catch (err) {
      console.error('Error formatting created date:', err);
      return 'Invalid date';
    }
  });

  const updatedAt = $derived(() => {
    if (!request?.updated_at) return 'N/A';
    try {
      return formatDate(new Date(Number(request.updated_at)));
    } catch (err) {
      console.error('Error formatting updated date:', err);
      return 'Invalid date';
    }
  });

  // Actions
  function handleEdit() {
    if (request?.original_action_hash) {
      const id = encodeHashToBase64(request.original_action_hash);
      goto(paths.requestEdit(id));
    }
  }

  /**
   * Removing asks first, with a reason box, through the app's own prompt: a reason is
   * required from anyone but the creator (ruling 51). Nothing is erased; the request
   * leaves the public lists and can be restored.
   */
  function handleDelete() {
    if (!request?.original_action_hash) return;
    modalStore.trigger({
      type: 'component',
      component: promptModal,
      meta: listingStatusPrompt('request', 'remove', isCreator),
      response: (response: { data: FormData } | undefined) => {
        if (response) void deleteNow(reasonFrom(response.data));
      }
    });
  }

  async function deleteNow(reason: string | null) {
    if (!request?.original_action_hash) return;
    try {
      await runEffect(requestsStore.removeRequest(request.original_action_hash, reason));

      toastStore.trigger({
        message: 'Request removed',
        background: 'variant-filled-success'
      });

      goto(paths.requests());
    } catch (err) {
      console.error('Failed to remove request:', err);
      toastStore.trigger({
        message: `Couldn't remove this request: ${err instanceof Error ? err.message : String(err)}`,
        background: 'variant-filled-error'
      });
    }
  }

  function handleRefresh() {
    window.location.reload();
  }

  // Clean up blob URLs when component is destroyed
  $effect(() => {
    return () => {
      if (creatorPictureUrl && creatorPictureUrl !== '/default_avatar.webp') {
        URL.revokeObjectURL(creatorPictureUrl);
      }
      if (organizationLogoUrl && organizationLogoUrl !== '/default_avatar.webp') {
        URL.revokeObjectURL(organizationLogoUrl);
      }
    };
  });

  // Load request data
  $effect(() => {
    async function loadRequestData() {
      try {
        isLoading = true;
        error = null;

        if (!requestHash()) {
          error = 'Invalid request ID';
          return;
        }

        // Show connecting message during connection and data load
        error = 'Connecting to network...';

        // Ensure connection using Effect patterns with retry and timeout
        await runEffect(useConnectionGuard());

        // Load request data
        request = await runEffect(requestsStore.getRequest(requestHash()!));

        // Clear the connecting message on success
        error = null;

        if (!request) {
          error = 'Request not found';
          return;
        }

        // Load creator data
        if (request.creator) {
          try {
            creator = await runEffect(usersStore.getUserByActionHash(request.creator));
          } catch (err) {
            console.error('Failed to load creator:', err);
            creator = null;
          }
        }

        // Load organization data
        if (request.organization) {
          try {
            organization = await runEffect(
              organizationsStore.getOrganizationByActionHash(request.organization)
            );
          } catch (err) {
            console.error('Failed to load organization:', err);
            organization = null;
          }
        }
      } catch (err) {
        console.error('Failed to load request data:', err);

        // Handle different types of errors with specific user-friendly messages
        if (err instanceof Error) {
          if (err.message.includes('Connection') || err.message.includes('Client not connected')) {
            error = 'Failed to connect to network. Please refresh the page.';
          } else if (err.message.includes('timeout') || err.message.includes('Timeout')) {
            error = 'Request timed out. Please check your connection and try again.';
          } else if (err.message.includes('not found') || err.message.includes('Not found')) {
            error = 'Request not found or may have been deleted.';
          } else if (err.message.includes('Invalid request ID')) {
            error = 'Invalid request ID. Please check the URL.';
          } else {
            // Show the actual error message but clean it up
            const cleanMessage = err.message.replace(
              /^(RequestError: )?Failed to get request: /,
              ''
            );
            error = `Unable to load request: ${cleanMessage}`;
          }
        } else {
          error = 'An unexpected error occurred. Please try again.';
        }
      } finally {
        isLoading = false;
      }
    }

    loadRequestData();
  });
</script>

<svelte:head>
  <title>{pageTitle(request?.title ?? 'Request')}</title>
  <meta
    name="description"
    content={request
      ? `Request details for ${request.title} - ${request.description}`
      : 'Request details'}
  />
</svelte:head>

<section class="container mx-auto space-y-6 p-4">
  <!-- Navigation -->
  <div class="flex items-center justify-between">
    <BackButton fallback={paths.requests()} />

    {#if request && (canEdit || canRemove)}
      <div class="flex gap-2">
        {#if canEdit}
          <button class="variant-filled-secondary btn" onclick={handleEdit}> Edit </button>
        {/if}

        {#if canRemove}
          <button class="variant-filled-error btn" onclick={handleDelete}> Remove </button>
        {/if}
      </div>
    {/if}
  </div>

  {#if retirementNotice}
    <div class="alert variant-soft-warning" data-testid="retirement-notice">
      <p><span class="variant-filled-warning chip">Retired</span> {retirementNotice}</p>
    </div>
  {/if}

  {#if error}
    <div class="alert variant-filled-error">
      <div class="alert-message">
        <h3 class="h3">Error</h3>
        <p>{error}</p>
      </div>
      <div class="alert-actions">
        <button class="variant-filled-primary btn" onclick={handleRefresh}> Retry </button>
      </div>
    </div>
  {:else if isLoading}
    <div class="flex h-64 items-center justify-center">
      <span class="loading loading-spinner text-primary"></span>
      <p class="ml-4">Loading request...</p>
    </div>
  {:else if request}
    <!-- Main Content -->
    <div class="space-y-6">
      <!-- Header Card -->
      <div class="card p-6">
        <header class="mb-6">
          <h1 class="h1 mb-4 flex items-center gap-3 text-primary-500">
            {request.title}
            <span
              class="chip shrink-0"
              class:variant-ghost-success={request.status === ListingStatus.Active}
              class:variant-ghost-tertiary={request.status === ListingStatus.Archived}
            >
              {request.status}
            </span>
          </h1>
          {#if creator}
            <p class="mb-4 text-lg" data-testid="listing-by">
              Requested by
              <a
                class="anchor font-semibold"
                href={paths.userProfile(creator.original_action_hash!)}
                >{formatUserName(creator.name)}</a
              >{#if organization}, for <a
                  class="anchor font-semibold"
                  href={paths.organizationDetail(organization.original_action_hash)}
                  data-testid="listing-for-organization">{organization.name}</a
                >{/if}
            </p>
          {/if}
          <MarkdownRenderer
            content={request.description || 'No description provided.'}
            class="text-lg text-surface-600 dark:text-surface-400"
          />
        </header>

        <!-- Service Type -->
        <section class="mb-6">
          <h3 class="h4 mb-3 font-semibold">Service Type</h3>
          {#if request.service_type_hash}
            <div class="flex flex-wrap gap-2">
              <ServiceTypeTag serviceTypeActionHash={request.service_type_hash} showLink={true} />
            </div>
          {:else if termsState(request) === 'loading'}
            <p class="text-surface-500">{TERMS_LOADING}</p>
          {:else if termsState(request) === 'failed'}
            <p class="text-warning-700 dark:text-warning-300">{TERMS_FAILED}</p>
          {:else}
            <p class="text-surface-500">No service type specified.</p>
          {/if}
        </section>

        <!-- Medium of Exchange -->
        <section class="mb-6">
          <h3 class="h4 mb-3 font-semibold">Preferred mediums of exchange</h3>
          {#if request.medium_of_exchange_hashes && request.medium_of_exchange_hashes.length > 0}
            <div class="flex flex-wrap gap-2">
              {#each request.medium_of_exchange_hashes as mediumHash}
                <MediumOfExchangeTag mediumOfExchangeActionHash={mediumHash} />
              {/each}
            </div>
          {:else if termsState(request) === 'loading'}
            <p class="text-surface-500">{TERMS_LOADING}</p>
          {:else if termsState(request) === 'failed'}
            <p class="text-warning-700 dark:text-warning-300">{TERMS_FAILED}</p>
          {:else}
            <p class="text-surface-500">No medium of exchange specified.</p>
          {/if}
        </section>

        <!-- Request Details Grid -->
        <section class="grid grid-cols-1 gap-6 md:grid-cols-2">
          <!-- Timeframe (#380) -->
          {#if request?.timeframe}
            <div>
              <h3 class="h4 mb-2 font-semibold">Timeframe</h3>
              <p>{timeframeLabel(request.timeframe)}</p>
            </div>
          {/if}

          <!-- Time Estimate -->
          {#if hasEstimate(request.time_estimate_hours)}
            <div>
              <h3 class="h4 mb-2 font-semibold">Estimated time</h3>
              <!-- The listing's estimate, a decimal printed as written (#525). -->
              <p>{estimateLabel(request.time_estimate_hours)}</p>
            </div>
          {/if}

          <!-- Time Information -->
          <div>
            <h3 class="h4 mb-2 font-semibold">Time Information</h3>
            <p><strong>Time Zone:</strong> {request.time_zone || 'Not specified'}</p>
            <p>
              <strong>Time Preference:</strong>
              {TimePreferenceHelpers.getDisplayValue(request.time_preference)}
            </p>
          </div>

          <!-- Interaction Type -->
          {#if request.interaction_type}
            <div>
              <h3 class="h4 mb-2 font-semibold">Interaction Type</h3>
              <p>{request.interaction_type === 'Virtual' ? 'Virtual' : 'In Person'}</p>
            </div>
          {/if}
        </section>

        <!-- Links -->
        {#if request.links && request.links.length > 0}
          <section class="mt-6">
            <h3 class="h4 mb-3 font-semibold">Related Links</h3>
            <ul class="list-inside list-disc space-y-1">
              {#each request.links as link}
                <li>
                  <ExternalLink
                    text={link}
                    class="text-primary-500 hover:underline dark:text-primary-400"
                  />
                </li>
              {/each}
            </ul>
          </section>
        {/if}
      </div>

      <!-- Creator/Organization Info -->
      <div class="card p-6">
        {#if request.organization}
          <!-- Organization info -->
          <div>
            <h3 class="h4 mb-4 font-semibold">Organization</h3>
            <div class="flex items-center gap-2">
              {#if organization}
                <div class="flex items-center gap-3">
                  <div class="avatar h-12 w-12 overflow-hidden rounded-full">
                    {#if organizationLogoUrl && organizationLogoUrl !== '/default_avatar.webp'}
                      <img
                        src={organizationLogoUrl}
                        alt={organization.name}
                        class="h-full w-full object-cover"
                      />
                    {:else}
                      <div
                        class="flex h-full w-full items-center justify-center bg-secondary-500 text-white"
                      >
                        <span class="text-lg font-semibold">
                          {organization.name ? organization.name.charAt(0).toUpperCase() : 'O'}
                        </span>
                      </div>
                    {/if}
                  </div>
                  <div>
                    <p class="font-semibold">{organization.name}</p>
                    {#if organization.description}
                      <p class="text-surface-600-300-token text-sm">
                        {stripMarkdown(organization.description).substring(0, 50)}...
                      </p>
                    {/if}
                  </div>
                </div>
              {:else}
                <a
                  href={paths.organizationDetail(request.organization)}
                  class="text-primary-500 hover:underline dark:text-primary-400"
                >
                  View Organization
                </a>
              {/if}
            </div>

            <!-- Organization Coordinators -->
            {#if organization?.coordinators && organization.coordinators.length > 0}
              <div class="mt-4">
                <p class="mb-2 text-sm font-medium">Exchange Coordinators:</p>
                <div class="flex flex-wrap gap-2">
                  {#each organization.coordinators as coordinator}
                    <a
                      href={paths.userProfile(coordinator)}
                      class="variant-soft-secondary chip hover:variant-soft-primary"
                    >
                      View Coordinator
                    </a>
                  {/each}
                </div>
              </div>
            {/if}
          </div>
        {:else}
          <!-- Creator info (only show if not an organization request) -->
          <div>
            <h3 class="h4 mb-4 font-semibold">Creator</h3>
            <div class="flex items-center gap-2">
              {#if creator}
                <a href={paths.userProfile(creator.original_action_hash!)}>
                  <div class="flex items-center gap-3">
                    <div class="avatar h-12 w-12 overflow-hidden rounded-full">
                      {#if creatorPictureUrl && creatorPictureUrl !== '/default_avatar.webp'}
                        <img
                          src={creatorPictureUrl}
                          alt={creator.name}
                          class="h-full w-full object-cover"
                        />
                      {:else}
                        <div
                          class="flex h-full w-full items-center justify-center bg-primary-500 text-white dark:bg-primary-400"
                        >
                          <span class="text-lg font-semibold">
                            {creator.name ? creator.name.charAt(0).toUpperCase() : 'U'}
                          </span>
                        </div>
                      {/if}
                    </div>
                    <div>
                      <p class="font-semibold">Name: {creator.name}</p>
                      {#if creator.nickname}
                        <p class="text-surface-600-300-token text-sm">
                          Nickname/Handle: {creator.nickname}
                        </p>
                      {/if}
                    </div>
                  </div>
                </a>
              {:else if request.creator}
                <a
                  href={paths.userProfile(request.creator)}
                  class="text-primary-500 hover:underline dark:text-primary-400"
                >
                  View Creator Profile
                </a>
              {:else}
                <span class="italic text-surface-500">Unknown creator</span>
              {/if}
            </div>
          </div>
        {/if}
      </div>
    </div>

    <!-- Notice for interested users -->
    {#if currentUser && request?.creator?.toString() !== currentUser?.original_action_hash?.toString()}
      {#if currentUser && !isUserApproved(currentUser)}
        <!-- User needs approval -->
        <div class="card variant-soft-warning p-4">
          <div class="flex items-center gap-2">
            <span class="material-symbols-outlined">info</span>
            <p class="text-sm">
              Your account is pending approval before you can respond to requests.
            </p>
          </div>
        </div>
      {/if}
    {/if}

    <!-- Interest and contact -->
    {#if request}
      <ListingInterest
        listingHash={request.original_action_hash}
        listingType="Request"
        listingTitle={request.title}
        {creator}
        {organization}
        isCreator={!!(
          request.creator &&
          usersStore.currentUser?.original_action_hash &&
          request.creator.toString() === usersStore.currentUser.original_action_hash.toString()
        )}
      />
    {/if}

    <!-- Metadata Footer -->
    <div class="text-center text-sm text-surface-500 dark:text-surface-400">
      <p>Created {createdAt()} {updatedAt() !== 'N/A' ? `• Updated ${updatedAt()}` : ''}</p>
    </div>
  {:else}
    <div class="card p-8 text-center">
      <h2 class="h2 mb-4">Request Not Found</h2>
      <p class="mb-4 text-surface-600 dark:text-surface-400">
        The requested request could not be found or may have been removed.
      </p>
      <button class="variant-filled-primary btn" onclick={() => goto(paths.requests())}>
        Browse All Requests
      </button>
    </div>
  {/if}
</section>
