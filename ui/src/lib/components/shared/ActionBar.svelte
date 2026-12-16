<script lang="ts">
  import { suspensionEnd } from '$lib/utils/suspension';
  import { page } from '$app/state';
  import administrationStore from '$lib/stores/administration.store.svelte';
  import usersStore from '$lib/stores/users.store.svelte';
  import { AdministrationEntity, type StatusType } from '$lib/types/holochain';
  import type { UIUser, UIOrganization, UIStatus, Revision } from '$lib/types/ui';
  import { queueAndReverseModal } from '$lib/utils';
  import { runEffect } from '$lib/utils/effect';
  import {
    getModalStore,
    getToastStore,
    type ModalComponent,
    type ModalSettings
  } from '@skeletonlabs/skeleton';
  import type { ConfirmModalMeta, PromptModalMeta } from '$lib/types/ui';
  import PromptModal from '$lib/components/shared/dialogs/PromptModal.svelte';
  import ConfirmModal from '$lib/components/shared/dialogs/ConfirmModal.svelte';
  import StatusHistoryModal from '$lib/components/shared/status/StatusHistoryModal.svelte';
  import { storeEventBus } from '$lib/stores/storeEvents';
  import { onMount } from 'svelte';
  import { useErrorBoundary } from '$lib/composables/ui/useErrorBoundary.svelte';
  import { ADMINISTRATION_CONTEXTS } from '$lib/errors/error-contexts';
  import ErrorDisplay from '$lib/components/shared/ErrorDisplay.svelte';
  import { paths } from '$lib/paths';
  import { cleanReason } from '$lib/utils/admin-contacts';
  import { hashesEqual } from '$lib/utils/hash-label';

  type Props = {
    entity: UIUser | UIOrganization;
  };
  const { entity }: Props = $props();

  const modalStore = getModalStore();
  const toastStore = getToastStore();
  const { administrators } = $derived(administrationStore);
  let isTheOnlyAdmin = $derived(administrators.length === 1);
  const entityType =
    'user_type' in entity ? AdministrationEntity.Users : AdministrationEntity.Organizations;

  let userStatus: UIStatus | null = $state(null);

  // Error boundary for status operations
  const statusErrorBoundary = useErrorBoundary({
    context: ADMINISTRATION_CONTEXTS.GET_LATEST_STATUS,
    enableLogging: true,
    enableToast: false, // We'll handle toast manually for better UX
    enableFallback: true,
    maxRetries: 2
  });

  // Error boundary for update operations
  const updateErrorBoundary = useErrorBoundary({
    context: ADMINISTRATION_CONTEXTS.UPDATE_USER_STATUS,
    enableLogging: true,
    enableToast: false,
    maxRetries: 1
  });

  async function loadStatusRecord() {
    if (entity?.original_action_hash) {
      const statusRecord = await statusErrorBoundary.execute(
        administrationStore.getLatestStatusForEntity(entity.original_action_hash, entityType),
        null // fallback to null if status load fails
      );
      userStatus = statusRecord;
    }
  }

  $effect(() => {
    // Only load status when entity changes or we don't have user status yet
    if (entity?.original_action_hash && !userStatus) {
      loadStatusRecord();
    }
  });

  onMount(() => {
    // Listen for status update events
    const unsubscribeUser = storeEventBus.on('user:status:updated', (event) => {
      console.log('Debug ActionBar - User status update event received:', event);
      if (
        entityType === AdministrationEntity.Users &&
        hashesEqual(event.user.original_action_hash, entity.original_action_hash)
      ) {
        console.log('Debug ActionBar - Refreshing status for current user');
        loadStatusRecord();
      }
    });

    const unsubscribeOrg = storeEventBus.on('organization:status:updated', (event) => {
      console.log('Debug ActionBar - Organization status update event received:', event);
      if (
        entityType === AdministrationEntity.Organizations &&
        hashesEqual(event.organization.original_action_hash, entity.original_action_hash)
      ) {
        console.log('Debug ActionBar - Refreshing status for current organization');
        loadStatusRecord();
      }
    });

    return () => {
      unsubscribeUser();
      unsubscribeOrg();
    };
  });

  const suspendTemporarilyModalMeta: PromptModalMeta = $derived({
    id: 'suspend-temporarily',
    message: `What is the reason and duration of suspension for this ${entityType === AdministrationEntity.Users ? 'user' : 'organization'}?`,
    inputs: [
      {
        name: 'reason',
        label: 'Reason',
        type: 'text',
        placeholder: 'Enter a reason',
        required: true
      },
      {
        name: 'duration',
        label: 'Number of days',
        type: 'number',
        placeholder: 'Number of days',
        value: '1',
        min: 1,
        max: 365,
        required: true
      }
    ]
  });

  const suspendIndefinitelyModalMeta: PromptModalMeta = $derived({
    id: 'suspend-indefinitely',
    message: `What is the reason of the suspension for this ${entityType === AdministrationEntity.Users ? 'user' : 'organization'}?`,
    inputs: [
      {
        name: 'reason',
        label: 'Reason',
        type: 'text',
        placeholder: 'Enter a reason',
        required: true
      }
    ]
  });

  const promptModalComponent: ModalComponent = { ref: PromptModal };
  const promptModal = (meta: PromptModalMeta): ModalSettings => {
    return {
      type: 'component',
      component: promptModalComponent,
      meta,
      response: async (response) => {
        if (!response) return;

        // Each prompt routes by its own id; nothing falls through to a suspension.
        switch (meta.id) {
          case 'suspend-temporarily':
            await handleSuspendTemporarily(response.data);
            break;
          case 'suspend-indefinitely':
            await handleSuspendIndefinitely(response.data);
            break;
        }

        modalStore.close();
      }
    };
  };

  const confirmModalComponent: ModalComponent = { ref: ConfirmModal };
  const confirmModal = (meta: ConfirmModalMeta): ModalSettings => {
    return {
      type: 'component',
      component: confirmModalComponent,
      meta,
      response: async (r) => {
        if (r) {
          switch (meta.id) {
            case 'unsuspend':
              await updateStatus({ status_type: 'accepted' });
              break;
            case 'remove-administrator':
              await removeAdministrator();
              break;
            case 'accept-user':
            case 'accept-organization':
              await acceptEntity();
              break;
            case 'reject-user':
            case 'reject-organization':
              await updateStatus({ status_type: 'rejected', reason: cleanReason(decisionNote) });
              decisionNote = '';
              break;
          }

          modalStore.close();
        }
      }
    };
  };

  function statusHistoryModal(history: Revision[]): ModalSettings {
    return {
      type: 'component',
      component: { ref: StatusHistoryModal },
      meta: {
        statusHistory: [...history], // Sanitize for Svelte 5 state proxies
        title: `${entityType === AdministrationEntity.Users ? 'User' : 'Organization'} Status History`
      }
    };
  }

  function handleAcceptModal() {
    queueAndReverseModal(
      confirmModal({
        id: entityType === AdministrationEntity.Users ? 'accept-user' : 'accept-organization',
        message: `Are you sure you want to accept this ${entityType === AdministrationEntity.Users ? 'user' : 'organization'}?`,
        confirmLabel: 'Yes',
        cancelLabel: 'No'
      }),
      modalStore
    );
  }

  // The decision on a pending application is made at the bottom of the details
  // screen, after the whole application (#331). One message box serves both a
  // request for more information (required) and a rejection reason (optional).
  let decisionNote = $state('');
  const hasDecisionNote = $derived(decisionNote.trim().length > 0);

  async function approveApplication() {
    await acceptEntity();
  }

  // Accepting goes through approveUser and approveOrganization rather than a
  // plain status update: they also announce the acceptance (user:accepted,
  // organization:accepted), which is what the hREA store listens for to create
  // the member's or organisation's agent. A plain update was accepted in the
  // DNA with no agent until something else synced it (#339 review). The latest
  // status read on mount stands in for the entity's own, which may be stale.
  async function acceptEntity() {
    if (!userStatus?.original_action_hash) {
      toastStore.trigger({
        message: 'Status information is missing. Please refresh and try again.',
        background: 'variant-filled-error'
      });
      return;
    }
    const acceptance =
      entityType === AdministrationEntity.Users
        ? administrationStore.approveUser({ ...(entity as UIUser), status: userStatus })
        : administrationStore.approveOrganization({
            ...(entity as UIOrganization),
            status: userStatus
          });
    const result = await updateErrorBoundary.execute(acceptance);
    toastStore.trigger(
      result !== null
        ? {
            message: `${entityType === AdministrationEntity.Users ? 'User' : 'Organization'} status updated successfully.`,
            background: 'variant-filled-success'
          }
        : {
            message: 'Failed to update status. Please try again.',
            background: 'variant-filled-error'
          }
    );
  }

  async function requestInformation() {
    const reason = cleanReason(decisionNote);
    if (!reason) return;
    // Stays pending: the request is recorded as the status reason.
    await updateStatus({ status_type: 'pending', reason });
    decisionNote = '';
  }

  function handleRejectModal() {
    queueAndReverseModal(
      confirmModal({
        id: entityType === AdministrationEntity.Users ? 'reject-user' : 'reject-organization',
        message: `Reject this ${entityType === AdministrationEntity.Users ? 'user' : 'organization'}? ${
          hasDecisionNote
            ? 'Your message is shown to them as the reason.'
            : 'No reason will be given.'
        }`,
        confirmLabel: 'Reject',
        cancelLabel: 'Cancel'
      }),
      modalStore
    );
  }

  function handleUnsuspendModal() {
    queueAndReverseModal(
      confirmModal({
        id: 'unsuspend',
        message: `Are you sure you want to unsuspend this ${entityType === AdministrationEntity.Users ? 'user' : 'organization'}?`,
        confirmLabel: 'Yes',
        cancelLabel: 'No'
      }),
      modalStore
    );
  }

  function handlePromptModal(type: 'indefinitely' | 'temporarily') {
    queueAndReverseModal(
      promptModal(
        type === 'indefinitely' ? suspendIndefinitelyModalMeta : suspendTemporarilyModalMeta
      ),
      modalStore
    );
  }

  async function updateStatus(newStatus: { status_type: string; reason?: string }) {
    const statusType = newStatus.status_type as StatusType;

    console.log('Debug ActionBar - updateStatus called:', {
      statusType,
      entity: entity.original_action_hash,
      userStatus,
      entityStatus: entity.status
    });

    if (!userStatus?.original_action_hash) {
      console.error('Debug ActionBar - No status information available');
      toastStore.trigger({
        message: 'Status information is missing. Please refresh and try again.',
        background: 'variant-filled-error'
      });

      return;
    }

    const previousActionHash = userStatus.previous_action_hash || userStatus.original_action_hash;

    const updateOperation =
      entityType === AdministrationEntity.Users
        ? administrationStore.updateUserStatus(
            entity.original_action_hash!,
            userStatus.original_action_hash,
            previousActionHash,
            { status_type: statusType, reason: newStatus.reason }
          )
        : administrationStore.updateOrganizationStatus(
            entity.original_action_hash!,
            userStatus.original_action_hash,
            previousActionHash,
            { status_type: statusType, reason: newStatus.reason }
          );

    // Use error boundary for the update operation
    const updateResult = await updateErrorBoundary.execute(updateOperation);

    if (updateResult !== null) {
      // Status will be updated automatically through store events
      toastStore.trigger({
        message: `${entityType === AdministrationEntity.Users ? 'User' : 'Organization'} status updated successfully.`,
        background: 'variant-filled-success'
      });
    } else {
      // Error boundary already handled logging, just show user-friendly message
      toastStore.trigger({
        message: 'Failed to update status. Please try again.',
        background: 'variant-filled-error'
      });
    }
  }

  function handleRemoveAdminModal() {
    queueAndReverseModal(
      confirmModal({
        id: 'remove-administrator',
        message: 'Do you really want to remove this administrator?',
        confirmLabel: 'Yes',
        cancelLabel: 'No'
      }),
      modalStore
    );
  }

  async function handleStatusHistoryModal() {
    if (!entity?.original_action_hash) return;

    const history = await statusErrorBoundary.execute(
      administrationStore.getEntityStatusHistory(entity),
      [] // fallback to empty array if history load fails
    );

    if (history && history.length > 0) {
      modalStore.trigger(statusHistoryModal(history));
      modalStore.update((modals) => modals.reverse());
    } else if (statusErrorBoundary.state.error) {
      // Error is already displayed by ErrorDisplay component
      console.warn('Failed to load status history for modal');
    } else {
      // No history available
      toastStore.trigger({
        message: 'No status history available for this entity.',
        background: 'variant-ghost-warning'
      });
    }
  }

  async function removeAdministrator() {
    if (entityType === AdministrationEntity.Users) {
      try {
        // Get the actual agent pubkeys for this user
        const agentPubKeys = await runEffect(
          usersStore.getUserAgents(entity.original_action_hash!)
        );

        await runEffect(
          administrationStore.removeNetworkAdministrator(entity.original_action_hash!, agentPubKeys)
        );
      } catch (error) {
        console.error('Failed to remove administrator:', error);
        toastStore.trigger({
          message: 'Failed to remove administrator. Please try again.',
          background: 'variant-filled-error'
        });
      }
    }
  }

  async function handleSuspendIndefinitely(data: FormData) {
    const reason = data.get('reason') as string;

    if (!entity.original_action_hash || !userStatus?.original_action_hash) return;

    try {
      const previousActionHash = userStatus.previous_action_hash || userStatus.original_action_hash;

      if (entityType === AdministrationEntity.Users) {
        await runEffect(
          administrationStore.updateUserStatus(
            entity.original_action_hash!,
            userStatus.original_action_hash,
            previousActionHash,
            { status_type: 'suspended indefinitely', reason }
          )
        );
      } else {
        await runEffect(
          administrationStore.updateOrganizationStatus(
            entity.original_action_hash!,
            userStatus.original_action_hash,
            previousActionHash,
            { status_type: 'suspended indefinitely', reason }
          )
        );
      }

      await loadStatusRecord();
      modalStore.close();
    } catch (error) {
      console.error('Error suspending indefinitely:', error);
      toastStore.trigger({
        message: 'Failed to suspend. Please try again.',
        background: 'variant-filled-error'
      });
    }
  }

  async function handleSuspendTemporarily(data: FormData) {
    const reason = data.get('reason') as string;
    const duration = parseInt(data.get('duration') as string, 10);

    if (!entity.original_action_hash || !userStatus?.original_action_hash) return;

    try {
      const suspendedUntil = suspensionEnd(duration);
      const previousActionHash = userStatus.previous_action_hash || userStatus.original_action_hash;

      if (entityType === AdministrationEntity.Users) {
        await runEffect(
          administrationStore.updateUserStatus(
            entity.original_action_hash!,
            userStatus.original_action_hash,
            previousActionHash,
            {
              status_type: 'suspended temporarily',
              reason,
              suspended_until: suspendedUntil
            }
          )
        );
      } else {
        await runEffect(
          administrationStore.updateOrganizationStatus(
            entity.original_action_hash!,
            userStatus.original_action_hash,
            previousActionHash,
            {
              status_type: 'suspended temporarily',
              reason,
              suspended_until: suspendedUntil
            }
          )
        );
      }

      await loadStatusRecord();
      modalStore.close();
    } catch (error) {
      console.error('Error suspending temporarily:', error);
      toastStore.trigger({
        message: 'Failed to suspend. Please try again.',
        background: 'variant-filled-error'
      });
    }
  }
</script>

<!-- Error display for status loading issues -->
{#if statusErrorBoundary.state.error}
  <ErrorDisplay
    error={statusErrorBoundary.state.error}
    context="Status loading"
    variant="inline"
    size="sm"
    showRetry={true}
    on:retry={() => loadStatusRecord()}
    on:dismiss={() => statusErrorBoundary.clearError()}
  />
{/if}

<!-- Error display for update operation issues -->
{#if updateErrorBoundary.state.error}
  <ErrorDisplay
    error={updateErrorBoundary.state.error}
    context="Status update"
    variant="inline"
    size="sm"
    showRetry={false}
    on:dismiss={() => updateErrorBoundary.clearError()}
  />
{/if}

<div class="flex flex-wrap items-center justify-center gap-4">
  {#if page.url.pathname === paths.adminAdministrators()}
    <button
      class="variant-filled-error btn rounded-lg"
      onclick={() => handleRemoveAdminModal()}
      disabled={isTheOnlyAdmin}
    >
      Remove as Administrator
    </button>
  {:else}
    <button class="variant-filled-tertiary btn rounded-lg" onclick={handleStatusHistoryModal}>
      Status History
    </button>
    {#if userStatus?.status_type === 'rejected'}
      <button class="variant-filled-success btn rounded-lg" onclick={handleAcceptModal}>
        Accept
      </button>
    {/if}

    {#if userStatus?.status_type === 'accepted'}
      <button
        class="variant-filled-warning btn rounded-lg"
        onclick={() => handlePromptModal('temporarily')}
      >
        Suspend Temporarily
      </button>
      <button
        class="variant-filled-error btn rounded-lg"
        onclick={() => handlePromptModal('indefinitely')}
      >
        Suspend Indefinitely
      </button>
    {/if}

    {#if userStatus?.status_type?.startsWith('suspended')}
      <button class="variant-filled-success btn rounded-lg" onclick={handleUnsuspendModal}>
        Unsuspend
      </button>
    {/if}
  {/if}
</div>

{#if page.url.pathname !== '/admin/administrators' && userStatus?.status_type === 'pending'}
  <!-- Decision on a pending application, after the whole application (#331) -->
  <section class="card mt-6 space-y-4 p-4" aria-labelledby="application-decision">
    <h3 id="application-decision" class="h4">Decision</h3>
    <label class="label">
      <span>Message to the applicant</span>
      <textarea
        class="textarea"
        rows="3"
        bind:value={decisionNote}
        placeholder={entityType === AdministrationEntity.Users
          ? 'What you need to know, or why the application is declined'
          : 'Why the application is declined'}
      ></textarea>
    </label>
    <p class="text-sm text-surface-400">
      {entityType === AdministrationEntity.Users
        ? 'Needed to request more information; optional when rejecting; not sent when approving.'
        : 'Optional when rejecting; not sent when approving.'}
    </p>
    <div class="flex flex-wrap justify-center gap-4">
      <button class="variant-filled-success btn rounded-lg" onclick={approveApplication}>
        Approve
      </button>
      {#if entityType === AdministrationEntity.Users}
        <button
          class="variant-filled-warning btn rounded-lg"
          onclick={requestInformation}
          disabled={!hasDecisionNote}
        >
          Request more information
        </button>
      {/if}
      <button class="variant-filled-error btn rounded-lg" onclick={handleRejectModal}>
        Reject
      </button>
    </div>
  </section>
{/if}
