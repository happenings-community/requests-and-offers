<script lang="ts">
  import { pageTitle } from '$lib/utils/page-title';
  import { formatDateTime } from '$lib/utils/dates';
  import { suspensionEndDate } from '$lib/utils/suspension';
  import { untrack } from 'svelte';
  import { page } from '$app/state';
  import { getModalStore, getToastStore, TabGroup, Tab } from '@skeletonlabs/skeleton';
  import type {
    ConfirmModalMeta,
    Revision,
    UIOrganization,
    UIRequest,
    UIOffer
  } from '$lib/types/ui';
  import ExternalLink from '$lib/components/shared/ExternalLink.svelte';
  import organizationsStore from '$lib/stores/organizations.store.svelte';
  import requestsStore from '$lib/stores/requests.store.svelte';
  import { decodeHashFromBase64, encodeHashToBase64, type ActionHash } from '@holochain/client';
  import administrationStore from '$lib/stores/administration.store.svelte';
  import { Avatar } from '@skeletonlabs/skeleton';
  import usersStore from '$lib/stores/users.store.svelte';
  import { formatUserName } from '$lib/schemas/users.schemas';
  import OrganizationMembersTable from '$lib/components/organizations/OrganizationMembersTable.svelte';
  import OrganizationCoordinatorsTable from '$lib/components/organizations/OrganizationCoordinatorsTable.svelte';
  import RequestsTable from '$lib/components/requests/RequestsTable.svelte';
  import StatusHistoryModal from '$lib/components/shared/status/StatusHistoryModal.svelte';
  import AddOrganizationMemberModal from '$lib/components/organizations/AddOrganizationMemberModal.svelte';
  import AddOrganizationCoordinatorModal from '$lib/components/organizations/AddOrganizationCoordinatorModal.svelte';
  import type { ModalComponent, ModalSettings } from '@skeletonlabs/skeleton';
  import ConfirmModal from '$lib/components/shared/dialogs/ConfirmModal.svelte';
  import { goto } from '$app/navigation';
  import { runEffect } from '$lib/utils/effect';
  import offersStore from '$lib/stores/offers.store.svelte';
  import OffersTable from '$lib/components/offers/OffersTable.svelte';
  import MarkdownRenderer from '$lib/components/shared/MarkdownRenderer.svelte';
  import { paths } from '$lib/paths';
  import { escapeHtml } from '$lib/utils/safe-html';
  import { useEffectTask } from '$lib/composables/ui/useEffectTask.svelte';
  import { Exit, Option } from 'effect';
  import type { Record as HolochainRecord } from '@holochain/client';
  import type { AdministrationError } from '$lib/errors/administration.errors';

  const modalStore = getModalStore();
  const toastStore = getToastStore();
  const organizationHash = page.params.id
    ? (decodeHashFromBase64(page.params.id) as ActionHash)
    : null;

  let agentIsCoordinator = $state(false);
  // The creator of a proposal that has not been approved yet: it has no coordinator,
  // and only its creator holds a pointer to it. They may edit or withdraw it.
  let agentIsProposer = $state(false);
  let agentIsMember = $state(false);
  let organization = $state<UIOrganization | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let tabSet = $state(0);

  // Contact display
  let resolvedContactName = $state('');

  // Table controls
  let memberSearchQuery = $state('');
  let memberSortBy = $state<'name' | 'role' | 'status'>('name');
  let memberSortOrder = $state<'asc' | 'desc'>('asc');

  let coordinatorSearchQuery = $state('');
  let coordinatorSortBy = $state<'name' | 'status'>('name');
  let coordinatorSortOrder = $state<'asc' | 'desc'>('asc');

  // Organization requests
  let organizationRequests: UIRequest[] = $state([]);
  let organizationOffers: UIOffer[] = $state([]);
  let isLoadingRequests = $state(false);
  let isLoadingOffers = $state(false);

  const currentUserIsAccepted = $derived(
    usersStore.currentUser?.status?.status_type === 'accepted'
  );

  const statusHistoryModalComponent: ModalComponent = { ref: StatusHistoryModal };
  const statusHistoryModal = (statusHistory: Revision[]): ModalSettings => ({
    type: 'component',
    component: statusHistoryModalComponent,
    meta: {
      statusHistory: [...statusHistory], // Sanitize for Svelte 5 state proxies
      title: 'Organization Status History'
    }
  });

  const addMemberModalComponent: ModalComponent = { ref: AddOrganizationMemberModal };
  const addMemberModal = (): ModalSettings => ({
    type: 'component',
    component: addMemberModalComponent,
    meta: {
      organization
    }
  });

  const addCoordinatorModalComponent: ModalComponent = { ref: AddOrganizationCoordinatorModal };
  const addCoordinatorModal = (): ModalSettings => ({
    type: 'component',
    component: addCoordinatorModalComponent,
    meta: {
      organization
    }
  });

  async function loadOrganization() {
    try {
      loading = true;
      error = null;
      if (!organizationHash) {
        throw new Error('Invalid organization ID');
      }
      organization = await runEffect(organizationsStore.getLatestOrganization(organizationHash));
      if (!organization) {
        throw new Error('Organization not found');
      }

      await runEffect(organizationsStore.setCurrentOrganization(organization));
    } catch (e) {
      error = e instanceof Error ? e.message : 'An unknown error occurred';
      organization = null;
    } finally {
      loading = false;
    }
  }

  async function loadOrganizationData() {
    if (!organization?.original_action_hash) return;

    try {
      isLoadingRequests = true;
      isLoadingOffers = true;

      const [organizationRequestsResult, organizationOffersResult] = await Promise.all([
        runEffect(requestsStore.getOrganizationRequests(organization.original_action_hash)),
        runEffect(offersStore.getOrganizationOffers(organization.original_action_hash))
      ]);

      organizationRequests = organizationRequestsResult;
      organizationOffers = organizationOffersResult;
    } catch (error) {
      console.error('Failed to load organization data:', error);
    } finally {
      isLoadingRequests = false;
      isLoadingOffers = false;
    }
  }

  async function isCoordinator() {
    if (!organization?.original_action_hash || !usersStore.currentUser?.original_action_hash) {
      agentIsCoordinator = false;
      return;
    }

    agentIsCoordinator = await runEffect(
      organizationsStore.isOrganizationCoordinator(
        organization.original_action_hash,
        usersStore.currentUser.original_action_hash
      )
    );
  }

  async function isProposer() {
    const org = organization;
    const user = usersStore.currentUser;
    if (!org?.original_action_hash || !user?.original_action_hash || org.coordinators.length > 0) {
      agentIsProposer = false;
      return;
    }

    const orgHash = encodeHashToBase64(org.original_action_hash);
    try {
      const mine = await runEffect(
        organizationsStore.getUserOrganizations(user.original_action_hash)
      );
      agentIsProposer = mine.some(
        (candidate) =>
          candidate.original_action_hash &&
          encodeHashToBase64(candidate.original_action_hash) === orgHash
      );
    } catch (error) {
      console.error('Failed to check whether this is your proposal:', error);
      agentIsProposer = false;
    }
  }

  async function isMember() {
    if (!organization?.original_action_hash || !usersStore.currentUser?.original_action_hash) {
      agentIsMember = false;
      return;
    }

    agentIsMember = organization?.members.some(
      (member) =>
        encodeHashToBase64(member) ===
        encodeHashToBase64(usersStore.currentUser?.original_action_hash!)
    );
  }

  $effect(() => {
    if (organization && usersStore.currentUser) {
      isCoordinator();
      isProposer();
      isMember();
      loadOrganizationData();
    }
  });

  $effect(() => {
    if (organization?.contact?.user_hash) {
      runEffect(usersStore.getUserByActionHash(organization.contact.user_hash)).then((user) => {
        if (user) resolvedContactName = formatUserName(user.name);
      });
    } else {
      resolvedContactName = '';
    }
  });
  $inspect(organization?.contact);
  // Load organization when the component mounts
  $effect(() => {
    // untrack: the refresh writes the current user, which must not re-run this effect
    untrack(() =>
      Promise.all([loadOrganization(), runEffect(usersStore.refreshCurrentUser())]).catch((err) =>
        console.error('Failed to load the organisation page:', err)
      )
    );
  });

  let organizationLogoUrl = $derived.by(() =>
    organization?.logo
      ? URL.createObjectURL(new Blob([new Uint8Array(organization.logo)]))
      : '/default_avatar.webp'
  );

  // Clean up blob URLs when component is destroyed
  $effect(() => {
    return () => {
      if (organizationLogoUrl && organizationLogoUrl !== '/default_avatar.webp') {
        URL.revokeObjectURL(organizationLogoUrl);
      }
    };
  });

  async function handleStatusHistoryModal() {
    try {
      // Get status history directly as Revision[]
      const statusHistory = await runEffect(
        administrationStore.getEntityStatusHistory(organization!)
      );

      modalStore.trigger(statusHistoryModal(statusHistory));
      modalStore.update((modals) => modals.reverse());
    } catch (err) {
      console.error('Failed to fetch status history:', err);
      toastStore.trigger({
        message: 'Failed to load status history',
        background: 'variant-filled-error'
      });
    }
  }

  // A coordinator closes their organisation while it is accepted (ruling 60). It stays
  // readable, with its members and history, and only an administrator or steward
  // reopens it.
  const canClose = $derived(agentIsCoordinator && organization?.status?.status_type === 'accepted');
  // A fiber this page owns, so leaving mid-close cannot write into a destroyed page.
  const closeTask = useEffectTask<HolochainRecord, AdministrationError>();
  $effect(() => {
    const exit = closeTask.exit;
    if (Option.isNone(exit) || Exit.isInterrupted(exit.value)) return;
    if (Exit.isSuccess(exit.value)) {
      toastStore.trigger({ message: 'Organisation closed', background: 'variant-filled-success' });
      void loadOrganization();
    } else {
      toastStore.trigger({
        message: 'Failed to close the organisation',
        background: 'variant-filled-error'
      });
    }
  });

  async function handleCloseOrganization() {
    modalStore.trigger({
      type: 'component',
      component: { ref: ConfirmModal },
      meta: {
        id: 'close-organization',
        message: `Close <b>${escapeHtml(organization?.name ?? '')}</b>? It stays readable, with its members and history, and leaves the public lists. Its coordinators can only remove its listings; only an administrator or steward can reopen it.`,
        confirmLabel: 'Close organisation',
        cancelLabel: 'Cancel'
      } as ConfirmModalMeta,
      response: (confirmed: boolean) => {
        if (!confirmed || !organizationHash) return;
        closeTask.run(administrationStore.closeOrganization(organizationHash));
      }
    });
  }

  async function handleLeaveOrganization() {
    modalStore.trigger({
      type: 'component',
      component: { ref: ConfirmModal },
      meta: {
        id: 'leave-organization',
        message: 'Are you sure you want to leave this organization?',
        confirmLabel: 'Leave',
        cancelLabel: 'Cancel'
      } as ConfirmModalMeta,
      response: async (confirmed: boolean) => {
        if (confirmed) {
          try {
            if (!organizationHash) return;
            const success = await runEffect(organizationsStore.leaveOrganization(organizationHash));
            if (success) {
              toastStore.trigger({
                message: 'Successfully left the organization',
                background: 'variant-filled-success'
              });
              goto(paths.organizations());
            } else {
              toastStore.trigger({
                message: 'Failed to leave the organization',
                background: 'variant-filled-error'
              });
            }
          } catch (error) {
            toastStore.trigger({
              message: `Error: ${error}`,
              background: 'variant-filled-error'
            });
          }
        }
      }
    });
  }
</script>

<svelte:head>
  <title>{pageTitle(organization?.name ?? 'Organization')}</title>
</svelte:head>

<section class="flex flex-col items-center px-4 sm:px-6">
  {#if error}
    <div class="alert variant-filled-error" role="alert">
      <p>{error}</p>
      <button class="variant-soft btn btn-sm" onclick={loadOrganization}>Try Again</button>
    </div>
  {:else if loading}
    <div class="flex flex-col items-center gap-4">
      <span class="loading loading-spinner loading-lg"></span>
      <p>Loading organization...</p>
    </div>
  {:else if organization}
    <!-- Organization Header -->
    <div class="card w-full p-4 md:p-6">
      <header class="flex flex-col gap-4 sm:flex-row sm:items-center sm:gap-6">
        <Avatar src={organizationLogoUrl} width="w-24" />
        <div class="flex-1">
          <div class="flex items-center justify-between">
            <h1 class="h1">{organization.name}</h1>
            <div class="ml-4 flex flex-col gap-4">
              {#if agentIsCoordinator || agentIsProposer}
                <a
                  href={paths.organizationEdit(page.params.id!)}
                  class="variant-filled-primary btn"
                >
                  Edit Organization
                </a>
              {/if}
              {#if canClose}
                <button class="variant-soft-error btn" onclick={handleCloseOrganization}>
                  Close organisation
                </button>
              {/if}
              {#if currentUserIsAccepted && agentIsMember}
                <button class="variant-filled-error btn" onclick={handleLeaveOrganization}>
                  Leave Organization
                </button>
              {/if}
            </div>
          </div>
          <MarkdownRenderer content={organization.description} class="mt-4 text-lg" />
          <div class="mt-4 flex flex-col gap-2">
            <h3 class="h3 text-wrap">
              <b>Status :</b>
              <span
                class:text-primary-500={organization.status?.status_type === 'pending'}
                class:text-error-500={organization.status?.status_type === 'rejected' ||
                  organization.status?.status_type === 'suspended indefinitely'}
                class:text-green-400={organization.status?.status_type === 'accepted'}
                class:text-warning-500={organization.status?.status_type ===
                  `suspended temporarily`}
              >
                {organization.status?.status_type || 'pending'}
              </span>
            </h3>
            {#if organization?.status?.status_type && organization.status.status_type.startsWith('suspended')}
              <p class="text-wrap"><b>Reason :</b> {organization.status.reason}</p>
              {@const ends = suspensionEndDate(organization.status.suspended_until)}
              {#if ends}
                <p class="text-wrap">
                  <b>Suspended until :</b>
                  {formatDateTime(ends)}
                </p>
              {/if}
            {/if}
            <button class="variant-filled-secondary btn w-fit" onclick={handleStatusHistoryModal}>
              Status History
            </button>
          </div>
        </div>
      </header>

      <!-- Organization Details -->
      <div class="mt-6 grid grid-cols-1 gap-4 md:grid-cols-2">
        <div class="card p-4">
          <h3 class="h3 mb-2">Contact</h3>
          {#if organization.contact}
            <p>
              <strong>Contact Person:</strong>
              <a href={paths.userProfile(organization.contact.user_hash)} class="anchor">
                {resolvedContactName || '...'}
              </a>
              - {organization.contact.role}
            </p>
          {/if}
          {#if organization.also_known_as}
            <p><strong>Also known as:</strong> {organization.also_known_as}</p>
          {/if}
          <p><strong>Email:</strong> {organization.email}</p>
          <p><strong>Location:</strong> {organization.location}</p>
        </div>
        <div class="card p-4">
          <h3 class="h3 mb-2">Links</h3>
          <ul class="list-inside list-disc">
            {#each organization.urls as url}
              <li>
                <ExternalLink text={url} class="anchor" />
              </li>
            {/each}
          </ul>
        </div>
      </div>
    </div>

    <!-- Tabbed Interface -->
    <div class="card mt-6 w-full p-4 md:p-6">
      <TabGroup
        justify="justify-center"
        border="border-none"
        rounded="rounded-container-token"
        active="bg-primary-500 text-white"
        hover="hover:bg-primary-400-500-token"
        class="bg-surface-100-800-token/90 p-2 rounded-container-token"
      >
        <Tab bind:group={tabSet} name="members" value={0}>Members</Tab>
        <Tab bind:group={tabSet} name="coordinators" value={1}>Coordinators</Tab>
        <Tab bind:group={tabSet} name="requests" value={2}>Requests</Tab>
        <Tab bind:group={tabSet} name="offers" value={3}>Offers</Tab>

        <!-- Tab Panels -->
        <svelte:fragment slot="panel">
          {#if tabSet === 0}
            <!-- Members Tab -->
            <div
              class="bg-surface-100-800-token/90 card p-4 backdrop-blur-lg rounded-container-token"
            >
              <div class="mb-4 flex items-center justify-between gap-4">
                <div
                  class="input-group input-group-divider w-full max-w-sm grid-cols-[auto_1fr_auto]"
                >
                  <div class="input-group-shim">🔍</div>
                  <input
                    type="search"
                    placeholder="Search members..."
                    bind:value={memberSearchQuery}
                    class="border-0 bg-transparent ring-0 focus:ring-0"
                  />
                </div>
                {#if agentIsCoordinator && organization?.status?.status_type === 'accepted' && currentUserIsAccepted}
                  <button
                    class="variant-filled-primary btn"
                    onclick={() => modalStore.trigger(addMemberModal())}
                  >
                    Add Member
                  </button>
                {/if}
              </div>
              <OrganizationMembersTable
                {organization}
                searchQuery={memberSearchQuery}
                sortBy={memberSortBy}
                sortOrder={memberSortOrder}
                memberOnly
                title="Members"
              />
            </div>
          {:else if tabSet === 1}
            <!-- Coordinators Tab -->
            <div
              class="bg-surface-100-800-token/90 card p-4 backdrop-blur-lg rounded-container-token"
            >
              <div class="mb-4 flex items-center justify-between gap-4">
                <div
                  class="input-group input-group-divider w-full max-w-sm grid-cols-[auto_1fr_auto]"
                >
                  <div class="input-group-shim">🔍</div>
                  <input
                    type="search"
                    placeholder="Search coordinators..."
                    bind:value={coordinatorSearchQuery}
                    class="border-0 bg-transparent ring-0 focus:ring-0"
                  />
                </div>
                {#if agentIsCoordinator && organization?.status?.status_type === 'accepted' && currentUserIsAccepted}
                  <button
                    class="variant-filled-primary btn"
                    onclick={() => modalStore.trigger(addCoordinatorModal())}
                  >
                    Add Coordinator
                  </button>
                {/if}
              </div>
              <OrganizationCoordinatorsTable
                title="Coordinators"
                {organization}
                searchQuery={coordinatorSearchQuery}
                sortBy={coordinatorSortBy}
                sortOrder={coordinatorSortOrder}
              />
            </div>
          {:else if tabSet === 2}
            <!-- Requests Tab -->
            <div
              class="bg-surface-100-800-token/90 card p-4 backdrop-blur-lg rounded-container-token"
            >
              <div class="mb-4 flex items-center justify-between">
                <h3 class="h3">Organization Requests</h3>
                {#if (agentIsCoordinator || agentIsMember) && organization?.status?.status_type === 'accepted'}
                  <a
                    href={paths.requestCreate({
                      organization: decodeHashFromBase64(page.params.id!)
                    })}
                    class="variant-filled-primary btn">Create New Request</a
                  >
                {/if}
              </div>

              {#if isLoadingRequests}
                <div class="flex items-center justify-center p-8">
                  <span class="loading loading-spinner text-primary"></span>
                  <p class="ml-4">Loading organization requests...</p>
                </div>
              {:else if organizationRequests?.length > 0}
                <RequestsTable requests={organizationRequests} showCreator />
              {:else}
                <div class="flex flex-col items-center justify-center p-8">
                  <p class="mb-4 text-center text-lg">
                    This organization hasn't created any requests yet.
                  </p>
                  {#if organization?.status?.status_type !== 'accepted'}
                    <p class="text-center text-warning-500">
                      This organization needs to be accepted before creating requests.
                    </p>
                  {:else if agentIsCoordinator || agentIsMember}
                    <a
                      href={paths.requestCreate({
                        organization: decodeHashFromBase64(page.params.id!)
                      })}
                      class="variant-filled-primary btn">Create First Request</a
                    >
                  {/if}
                </div>
              {/if}
            </div>
          {:else if tabSet === 3}
            <!-- Offers Tab -->
            <div
              class="bg-surface-100-800-token/90 card p-4 backdrop-blur-lg rounded-container-token"
            >
              <div class="mb-4 flex items-center justify-between">
                <h3 class="h3">Organization Offers</h3>
                {#if (agentIsCoordinator || agentIsMember) && organization?.status?.status_type === 'accepted'}
                  <a
                    href={paths.offerCreate({
                      organization: decodeHashFromBase64(page.params.id!)
                    })}
                    class="variant-filled-primary btn">Create New Offer</a
                  >
                {/if}
              </div>

              {#if isLoadingOffers}
                <div class="flex items-center justify-center p-8">
                  <span class="loading loading-spinner text-primary"></span>
                  <p class="ml-4">Loading organization offers...</p>
                </div>
              {:else if organizationOffers?.length > 0}
                <OffersTable offers={organizationOffers} showCreator />
              {:else}
                <div class="flex flex-col items-center justify-center p-8">
                  <p class="mb-4 text-center text-lg">
                    This organization hasn't created any offers yet.
                  </p>
                  {#if organization?.status?.status_type !== 'accepted'}
                    <p class="text-center text-warning-500">
                      This organization needs to be accepted before creating offers.
                    </p>
                  {:else if agentIsCoordinator || agentIsMember}
                    <a
                      href={paths.offerCreate({
                        organization: decodeHashFromBase64(page.params.id!)
                      })}
                      class="variant-filled-primary btn">Create First Offer</a
                    >
                  {/if}
                </div>
              {/if}
            </div>
          {/if}
        </svelte:fragment>
      </TabGroup>
    </div>
  {:else}
    <div class="flex justify-center p-8">
      <p class="text-surface-600-300-token">Organization not found</p>
    </div>
  {/if}
</section>
