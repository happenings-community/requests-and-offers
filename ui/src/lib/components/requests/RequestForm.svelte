<script lang="ts">
  import { SERVICE_EXCHANGE_CODE } from '$lib/utils/exchange-ui';
  import { hasEstimate, readEstimate } from '$lib/utils/estimate';
  import { getToastStore, getModalStore, type ModalComponent } from '@skeletonlabs/skeleton';
  import { InputChip } from '@skeletonlabs/skeleton';
  import type { ActionHash } from '@holochain/client';
  import { Effect as E, Exit } from 'effect';
  import { useEffectTask } from '$lib/composables/ui/useEffectTask.svelte';
  import type { UIOrganization, UIRequest } from '$lib/types/ui';
  import type { RequestInput } from '$lib/types/holochain';
  import {
    type TimePreference,
    type ContactPreference,
    TimePreferenceHelpers,
    ContactPreferenceHelpers,
    InteractionType,
    ListingStatus
  } from '$lib/types/holochain';
  import usersStore from '$lib/stores/users.store.svelte';
  import organizationsStore from '$lib/stores/organizations.store.svelte';
  import { loadMocks } from '$lib/utils/load-mocks';
  import { shouldShowMockButtons } from '$lib/services/devFeatures.service';
  import TimeZoneSelect from '$lib/components/shared/TimeZoneSelect.svelte';
  import ServiceTypeSelector from '@/lib/components/service-types/ServiceTypeSelector.svelte';
  import MediumOfExchangeSelector from '@/lib/components/mediums-of-exchange/MediumOfExchangeSelector.svelte';
  import MediumOfExchangeSuggestionForm from '@/lib/components/mediums-of-exchange/MediumOfExchangeSuggestionForm.svelte';
  import mediumsOfExchangeStore from '$lib/stores/mediums_of_exchange.store.svelte';
  import offersStore from '$lib/stores/offers.store.svelte';
  import MarkdownToolbar from '$lib/components/shared/MarkdownToolbar.svelte';

  type Props = {
    request?: UIRequest;
    organizations?: UIOrganization[];
    mode: 'create' | 'edit';
    onSubmit: (request: RequestInput, organizationHash?: ActionHash) => Promise<void>;
    preselectedOrganization?: ActionHash;
  };

  const { request, mode = 'create', onSubmit, preselectedOrganization }: Props = $props();

  // Toast store for notifications
  const toastStore = getToastStore();
  const modalStore = getModalStore();

  // Form state
  let title = $state(request?.title ?? '');
  let description = $state(request?.description ?? '');
  let descriptionTextarea: HTMLTextAreaElement | undefined = $state(undefined);
  let serviceTypeHashes = $state<ActionHash[]>(
    request?.service_type_hash ? [request.service_type_hash] : []
  );

  // Time preference handling
  let timePreferenceType = $state<'Morning' | 'Afternoon' | 'Evening' | 'NoPreference' | 'Other'>(
    request?.time_preference
      ? TimePreferenceHelpers.isOther(request.time_preference)
        ? 'Other'
        : (request.time_preference as 'Morning' | 'Afternoon' | 'Evening' | 'NoPreference')
      : 'NoPreference'
  );
  let timePreferenceOther = $state<string>(
    request?.time_preference && TimePreferenceHelpers.isOther(request.time_preference)
      ? TimePreferenceHelpers.getValue(request.time_preference)
      : ''
  );

  // Contact preference handling
  let contactPreferenceType = $state<'Email' | 'Phone' | 'Other'>(
    request?.contact_preference
      ? ContactPreferenceHelpers.isOther(request.contact_preference)
        ? 'Other'
        : (request.contact_preference as 'Email' | 'Phone')
      : 'Email'
  );
  let contactPreferenceOther = $state<string>(
    request?.contact_preference && ContactPreferenceHelpers.isOther(request.contact_preference)
      ? ContactPreferenceHelpers.getValue(request.contact_preference)
      : ''
  );

  let timeZone = $state<string | undefined>(request?.time_zone ?? undefined);
  let selectedMediumOfExchange = $state<ActionHash[]>(request?.medium_of_exchange_hashes ?? []);
  let interactionType = $state<InteractionType>(
    request?.interaction_type ?? InteractionType.Virtual
  );
  let links = $state<string[]>(request?.links ?? []);
  let selectedOrganizationHash = $state<ActionHash | undefined>(
    preselectedOrganization || request?.organization
  );
  // The estimate is an exact decimal, so it stays text from the input to the zome (#380, #525).
  // A zero published before the form refused it is no estimate, so it opens blank (F19).
  let timeEstimateHours = $state<string>(
    hasEstimate(request?.time_estimate_hours) ? request.time_estimate_hours : ''
  );
  let timeEstimateError = $state('');
  let submitting = $state(false);
  let serviceTypesError = $state('');
  let linksError = $state('');
  let linksWarning = $state('');
  let pendingLink = $state('');
  let linksField: HTMLLabelElement | undefined = $state();
  let userCoordinatedOrganizations = $state<UIOrganization[]>([]);
  let publishedOrganization = $state<UIOrganization | null>(null);
  let isLoadingPublishedOrganization = $state(mode === 'edit');
  let isLoadingOrganizations = $state(true);
  let moesInitialized = $state(false);

  const publishedOrganizationName = $derived(publishedOrganization?.name);

  // Handle timezone change
  function handleTimezoneChange(value: string | undefined) {
    timeZone = value;
  }

  // A Service Exchange request needs the author to hold at least one
  // active offer: a Service Exchange names a real offer on both sides.
  // UI gate only; the zome stays permissive (the condition is temporal).
  let myOffersCount = $state<number | null>(null);

  const serviceExchangeSelected = $derived(
    mediumsOfExchangeStore.approvedMediumsOfExchange.some(
      (moe) =>
        moe.code === SERVICE_EXCHANGE_CODE &&
        selectedMediumOfExchange.some((h) => h.toString() === moe.original_action_hash?.toString())
    )
  );
  const serviceExchangeGated = $derived(serviceExchangeSelected && myOffersCount === 0);

  // Each background read is a fiber this form owns: leaving the form interrupts it, and a read
  // started again replaces one still in flight.
  const myOffersTask = useEffectTask<void, never>();
  const publishedOrganizationTask = useEffectTask<void, never>();
  const coordinatedOrganizationsTask = useEffectTask<void, never>();
  const mediumsOfExchangeTask = useEffectTask<void, never>();

  function loadMyOffers() {
    const me = usersStore.currentUser?.original_action_hash;
    if (!me) return;
    myOffersTask.run(
      offersStore.getUserOffers(me).pipe(
        E.tap((offers) =>
          E.sync(() => {
            myOffersCount = offers.length;
          })
        ),
        E.asVoid,
        E.catchAll((error) =>
          E.sync(() =>
            console.error('Error loading own offers for the Service Exchange gate:', error)
          )
        )
      )
    );
  }

  // Handle medium of exchange selection change
  function handleMediumOfExchangeChange(selectedHashes: ActionHash[]) {
    selectedMediumOfExchange = selectedHashes;
  }

  // Load user's coordinated organizations and MoEs immediately
  $effect(() => {
    loadCoordinatedOrganizations();
    loadPublishedOrganization();
    loadMediumsOfExchange();
    loadMyOffers();
  });

  // Update service types and mediums of exchange when request is loaded (for edit mode)
  $effect(() => {
    if (request && mode === 'edit') {
      // Update service types and mediums of exchange from the request
      if (request.service_type_hash) {
        serviceTypeHashes = [request.service_type_hash];
      }
      if (request.medium_of_exchange_hashes) {
        selectedMediumOfExchange = [...request.medium_of_exchange_hashes];
      }
    }
  });

  // In edit mode the listing may belong to an organization the viewer does
  // not coordinate, so resolve it by hash rather than from the coordinated list.
  function loadPublishedOrganization() {
    if (mode !== 'edit' || !selectedOrganizationHash) {
      isLoadingPublishedOrganization = false;
      return;
    }
    publishedOrganizationTask.run(
      organizationsStore.getOrganizationByActionHash(selectedOrganizationHash).pipe(
        E.tap((organization) =>
          E.sync(() => {
            publishedOrganization = organization;
          })
        ),
        E.asVoid,
        E.catchAll((error) =>
          E.sync(() => console.error('Error loading published organization:', error))
        ),
        // An interrupted read was replaced (the new run owns the flag) or the form is gone,
        // so only a read that finished lowers the flag.
        E.onExit((exit) =>
          Exit.isInterrupted(exit)
            ? E.void
            : E.sync(() => {
                isLoadingPublishedOrganization = false;
              })
        )
      )
    );
  }

  function loadCoordinatedOrganizations() {
    const me = usersStore.currentUser?.original_action_hash;
    if (!me) {
      isLoadingOrganizations = false;
      return;
    }

    isLoadingOrganizations = true;
    coordinatedOrganizationsTask.run(
      organizationsStore.getUserOrganizations(me).pipe(
        E.tap((organizations) =>
          E.sync(() => {
            // Only accepted organisations this member coordinates: posting for an
            // organisation is a coordinator's act (stewarding step 3), and the zome
            // refuses anyone else.
            const me = usersStore.currentUser?.original_action_hash?.toString();
            userCoordinatedOrganizations = organizations.filter(
              (org) =>
                org.status?.status_type === 'accepted' &&
                (org.coordinators ?? []).some((c) => c.toString() === me)
            );
          })
        ),
        E.asVoid,
        E.catchAll((error) =>
          E.sync(() => console.error('Error loading coordinated organizations:', error))
        ),
        // An interrupted read was replaced (the new run owns the flag) or the form is gone,
        // so only a read that finished lowers the flag.
        E.onExit((exit) =>
          Exit.isInterrupted(exit)
            ? E.void
            : E.sync(() => {
                isLoadingOrganizations = false;
              })
        )
      )
    );
  }

  function loadMediumsOfExchange() {
    if (moesInitialized) return;

    mediumsOfExchangeTask.run(
      mediumsOfExchangeStore.getApprovedMediumsOfExchange().pipe(
        E.tap(() =>
          E.sync(() => {
            moesInitialized = true;
          })
        ),
        E.asVoid,
        E.catchAll((error) =>
          E.sync(() => {
            console.error('Error loading mediums of exchange:', error);
            // Don't prevent form usage if MoEs fail to load
            moesInitialized = true;
          })
        )
      )
    );
  }

  // Form validation
  // Each required field and how it is named when missing. The submit button and the
  // "Still needed" line both read this, so they can never disagree.
  const stillNeeded = $derived(
    (
      [
        [title.trim().length > 0, 'title'],
        [description.trim().length > 0, 'description'],
        [serviceTypeHashes.length > 0, 'service type'],
        [selectedMediumOfExchange.length > 0, 'medium of exchange'],
        [timePreferenceType !== undefined, 'time preference'],
        [
          timePreferenceType !== 'Other' || timePreferenceOther.trim().length > 0,
          'your time preference'
        ],
        [contactPreferenceType !== undefined, 'contact preference'],
        [
          contactPreferenceType !== 'Other' || contactPreferenceOther.trim().length > 0,
          'your contact preference'
        ],
        [timeZone !== undefined, 'time zone'],
        [interactionType !== undefined, 'interaction type']
      ] as [boolean, string][]
    )
      .filter(([filled]) => !filled)
      .map(([, name]) => name)
  );
  const isValid = $derived(stillNeeded.length === 0);

  async function mockRequest() {
    submitting = true;

    try {
      // For mocked data, auto-create service types if none are selected
      let finalServiceTypeHashes = [...serviceTypeHashes];
      if (finalServiceTypeHashes.length === 0) {
        toastStore.trigger({
          message: 'Auto-generating service type for mocked request',
          background: 'variant-filled-info'
        });
      }

      const { createMockedRequests } = await loadMocks();
      const mockedRequest = (await createMockedRequests())[0];
      // Convert to RequestInput and use the selected service types
      const requestInput: RequestInput = {
        ...mockedRequest,
        // The organisation comes from the form's choice, not the mock (ruling 52)
        organization: undefined,
        organization_grant: null,
        status_reason: null,
        service_type_hash: finalServiceTypeHashes[0],
        medium_of_exchange_hashes: [...selectedMediumOfExchange]
      };
      await onSubmit(requestInput, selectedOrganizationHash);

      toastStore.trigger({
        message: 'Mocked request created successfully',
        background: 'variant-filled-success'
      });

      // Reset form
      title = '';
      description = '';
      serviceTypeHashes = [];
      timePreferenceType = 'NoPreference';
      timePreferenceOther = '';
      contactPreferenceType = 'Email';
      contactPreferenceOther = '';
      timeZone = undefined;
      selectedMediumOfExchange = [];
      interactionType = InteractionType.Virtual;
      links = [];
      selectedOrganizationHash = undefined;
    } catch (error) {
      toastStore.trigger({
        message: `Error creating mocked request: ${error}`,
        background: 'variant-filled-error'
      });
    } finally {
      submitting = false;
    }
  }

  // Handle form submission
  async function handleSubmit(event: Event) {
    event.preventDefault();

    if (!isValid) {
      toastStore.trigger({
        message: 'Please fill in all required fields',
        background: 'variant-filled-error'
      });
      return;
    }

    submitting = true;
    linksError = '';
    linksWarning = '';
    timeEstimateError = '';

    try {
      // A listing must name its service type
      if (serviceTypeHashes.length === 0) {
        serviceTypesError = 'Choose a service type';
        submitting = false;
        return;
      }

      // Refuse to save with a link typed but not added. Silently committing it
      // guesses at intent; silently dropping it loses their work.
      if (pendingLink.trim()) {
        linksWarning =
          'A link has been typed but not added. Go back to the Links field and add it, or clear it, before saving.';
        // Skeleton InputChip does not expose its input, so reach it through the label.
        (linksField?.querySelector('input.input-chip-field') as HTMLElement | null)?.focus();
        submitting = false;
        return;
      }

      // Validate links before submission
      if (links.some((link) => !link.trim())) {
        linksError = 'Links cannot be empty';
        submitting = false;
        return;
      }

      // The estimate: blank for none, zero refused (it means none, F19), a decimal comma
      // read as a dot.
      const { value: estimate, error: estimateError } = readEstimate(timeEstimateHours);
      if (estimateError) {
        timeEstimateError = estimateError;
        submitting = false;
        return;
      }

      // Prepare time preference
      const finalTimePreference: TimePreference =
        timePreferenceType === 'Other'
          ? TimePreferenceHelpers.createOther(timePreferenceOther)
          : timePreferenceType;

      // Prepare contact preference
      const finalContactPreference: ContactPreference =
        contactPreferenceType === 'Other'
          ? ContactPreferenceHelpers.createOther(contactPreferenceOther)
          : contactPreferenceType;

      const requestData: RequestInput = {
        title: title.trim(),
        description: description.trim(),
        contact_preference: finalContactPreference,
        time_preference: finalTimePreference,
        time_zone: timeZone,
        interaction_type: interactionType,
        time_estimate_hours: estimate,
        links: [...links],
        // #380: no inputs for these yet (part 2), so an edit keeps the request's own.
        timeframe: $state.snapshot(request?.timeframe) ?? null,
        amount: $state.snapshot(request?.amount) ?? null,
        service_type_hash: serviceTypeHashes[0],
        medium_of_exchange_hashes: [...selectedMediumOfExchange],
        status: ListingStatus.Active
      };

      await onSubmit(requestData, selectedOrganizationHash);

      toastStore.trigger({
        message: `Request ${mode === 'create' ? 'created' : 'updated'} successfully`,
        background: 'variant-filled-success'
      });

      // Reset form if creating
      if (mode === 'create') {
        title = '';
        description = '';
        serviceTypeHashes = [];
        timePreferenceType = 'NoPreference';
        timePreferenceOther = '';
        contactPreferenceType = 'Email';
        contactPreferenceOther = '';
        timeZone = undefined;
        selectedMediumOfExchange = [];
        interactionType = InteractionType.Virtual;
        links = [];
        timeEstimateHours = '';
        selectedOrganizationHash = undefined;
      }
    } catch (error) {
      toastStore.trigger({
        message: `Error ${mode === 'create' ? 'creating' : 'updating'} request: ${error}`,
        background: 'variant-filled-error'
      });
    } finally {
      submitting = false;
    }
  }

  // Function to open the suggest medium of exchange modal
  function openSuggestMediumModal() {
    const modalComponent: ModalComponent = {
      ref: MediumOfExchangeSuggestionForm,
      props: {
        onSubmitSuccess: () => {
          modalStore.close();
          toastStore.trigger({
            message: 'Thank you for your suggestion! It will be reviewed by administrators.',
            background: 'variant-filled-success'
          });
        },
        onCancel: () => {
          modalStore.close();
        }
      }
    };

    modalStore.trigger({
      type: 'component',
      component: modalComponent,
      title: 'Suggest New Medium of Exchange'
    });
  }
</script>

<form class="space-y-4" onsubmit={handleSubmit}>
  <!-- Title -->
  <label class="label">
    <span>Title <span class="text-error-500">*</span></span>
    <input
      type="text"
      class="input"
      placeholder="Enter request title"
      bind:value={title}
      required
    />
  </label>

  <!-- Description -->
  <label class="label">
    <span
      >Description <span class="text-error-500">*</span>
      <span class="text-sm">({description.length}/1000 characters)</span></span
    >
    <MarkdownToolbar
      textarea={descriptionTextarea}
      value={description}
      onchange={(v) => (description = v)}
    />
    <textarea
      class="textarea rounded-t-none"
      placeholder="Describe your request in detail (Markdown supported)"
      rows="4"
      bind:this={descriptionTextarea}
      bind:value={description}
      maxlength="1000"
      required
    ></textarea>
  </label>

  <!-- Service Types -->
  <div class="space-y-2">
    <ServiceTypeSelector
      selectedServiceTypes={serviceTypeHashes}
      onSelectionChange={(newSelection) => {
        serviceTypeHashes = newSelection;
      }}
      label="Service type"
      single={true}
      placeholder="Search and select service types..."
      required
      name="serviceTypes"
      id="request-service-types"
      disabled={mode === 'edit'}
    />
    {#if mode === 'edit'}
      <p class="text-sm text-surface-600 dark:text-surface-400">
        A request's service type can't be changed. For a different one, publish a new request.
      </p>
    {/if}
    {#if serviceTypesError}
      <p class="mt-1 text-sm text-error-500">{serviceTypesError}</p>
    {/if}
  </div>

  <!-- Medium of Exchange Section -->
  <div class="card variant-ghost-surface p-4">
    <div class="mb-2 flex items-center justify-between">
      <h3 class="h3">Medium of Exchange</h3>
      {#if mode !== 'edit'}
        <button
          type="button"
          class="variant-ghost-primary btn btn-sm"
          onclick={openSuggestMediumModal}
          title="Suggest a new medium of exchange for administrator review"
        >
          💡 Suggest New
        </button>
      {/if}
    </div>
    <MediumOfExchangeSelector
      selectedMediums={selectedMediumOfExchange}
      onSelectionChange={handleMediumOfExchangeChange}
      label="Medium of Exchange"
      placeholder="Select how you'd like to be compensated..."
      required={true}
      name="mediumOfExchange"
      id="request-medium-of-exchange"
      mode="multiple"
      disabled={mode === 'edit'}
    />
    {#if mode === 'edit'}
      <p class="text-sm text-surface-600 dark:text-surface-400">
        A request's mediums of exchange can't be changed. For different ones, publish a new request.
      </p>
    {/if}
  </div>

  <div class="grid grid-cols-1 gap-4">
    <!-- Interaction Type -->
    <div class="card variant-ghost-surface p-4">
      <h3 class="h3 mb-2">Interaction Type <span class="text-error-500">*</span></h3>
      <div class="flex flex-col space-y-2">
        <label class="flex items-center space-x-2">
          <input
            type="radio"
            class="radio"
            name="interactionType"
            value={InteractionType.Virtual}
            bind:group={interactionType}
          />
          <span>Virtual</span>
        </label>
        <label class="flex items-center space-x-2">
          <input
            type="radio"
            class="radio"
            name="interactionType"
            value={InteractionType.InPerson}
            bind:group={interactionType}
          />
          <span>In-Person</span>
        </label>
      </div>
    </div>
  </div>

  <!-- Estimated time: the listing's estimate of the task, never exchanged (#380) -->
  <label class="label">
    <span>Estimated time in hours (optional)</span>
    <input
      type="text"
      inputmode="decimal"
      class="input"
      placeholder="For example 2 or 1.5"
      bind:value={timeEstimateHours}
      onblur={() => (timeEstimateError = readEstimate(timeEstimateHours).error ?? '')}
      aria-invalid={timeEstimateError ? 'true' : undefined}
      data-testid="request-time-estimate"
    />
    {#if timeEstimateError}
      <p class="mt-1 text-sm text-error-500">{timeEstimateError}</p>
    {/if}
  </label>

  <!-- Time and Contact Preferences -->
  <div class="grid grid-cols-1 gap-4 md:grid-cols-2">
    <!-- Time Preference -->
    <div class="card variant-ghost-surface p-4">
      <h3 class="h3 mb-2">Time Preference <span class="text-error-500">*</span></h3>
      <div class="flex flex-col space-y-2">
        <label class="flex items-center space-x-2">
          <input
            type="radio"
            class="radio"
            name="timePreference"
            value="Morning"
            bind:group={timePreferenceType}
          />
          <span>Morning</span>
        </label>
        <label class="flex items-center space-x-2">
          <input
            type="radio"
            class="radio"
            name="timePreference"
            value="Afternoon"
            bind:group={timePreferenceType}
          />
          <span>Afternoon</span>
        </label>
        <label class="flex items-center space-x-2">
          <input
            type="radio"
            class="radio"
            name="timePreference"
            value="Evening"
            bind:group={timePreferenceType}
          />
          <span>Evening</span>
        </label>
        <label class="flex items-center space-x-2">
          <input
            type="radio"
            class="radio"
            name="timePreference"
            value="NoPreference"
            bind:group={timePreferenceType}
          />
          <span>No Preference</span>
        </label>
        <label class="flex items-center space-x-2">
          <input
            type="radio"
            class="radio"
            name="timePreference"
            value="Other"
            bind:group={timePreferenceType}
          />
          <span>Other</span>
        </label>
        {#if timePreferenceType === 'Other'}
          <input
            type="text"
            class="input mt-2"
            placeholder="Specify time preference..."
            bind:value={timePreferenceOther}
            required
          />
        {/if}
      </div>
    </div>

    <!-- Contact Preference -->
    <div class="card variant-ghost-surface p-4">
      <h3 class="h3 mb-2">Contact Preference <span class="text-error-500">*</span></h3>
      <div class="flex flex-col space-y-2">
        <label class="flex items-center space-x-2">
          <input
            type="radio"
            class="radio"
            name="contactPreference"
            value="Email"
            bind:group={contactPreferenceType}
          />
          <span>Email</span>
        </label>
        <label class="flex items-center space-x-2">
          <input
            type="radio"
            class="radio"
            name="contactPreference"
            value="Phone"
            bind:group={contactPreferenceType}
          />
          <span>Phone</span>
        </label>
        <label class="flex items-center space-x-2">
          <input
            type="radio"
            class="radio"
            name="contactPreference"
            value="Other"
            bind:group={contactPreferenceType}
          />
          <span>Other</span>
        </label>
        {#if contactPreferenceType === 'Other'}
          <input
            type="text"
            class="input mt-2"
            placeholder="Specify contact preference..."
            bind:value={contactPreferenceOther}
            required
          />
        {/if}
      </div>
    </div>
  </div>

  <!-- Time Zone -->
  <TimeZoneSelect value={timeZone} onchange={handleTimezoneChange} required />

  <!-- Links -->
  <label class="label" bind:this={linksField}>
    <span>Links (optional)</span>
    <p class="text-sm text-surface-600 dark:text-surface-400">
      Type a link and press Enter to add it.
    </p>
    <InputChip bind:value={links} bind:input={pendingLink} name="links" placeholder="https://" />
    {#if linksError}
      <p class="mt-1 text-sm text-error-500">{linksError}</p>
    {/if}
    {#if linksWarning}
      <aside class="alert variant-soft-warning mt-2 text-sm" role="alert">{linksWarning}</aside>
    {/if}
  </label>

  <!-- Organization -->
  <div class="flex flex-col">
    <label class="label">
      <span>Organization (optional)</span>
      {#if mode === 'edit'}
        {#if isLoadingPublishedOrganization}
          <div class="flex items-center gap-2">
            <span class="loading loading-spinner loading-sm"></span>
            <span class="text-sm">Loading organizations...</span>
          </div>
        {:else}
          <p class="text-sm">
            {publishedOrganizationName ?? 'No organization'}
          </p>
        {/if}
        <p class="text-xs text-surface-500">This cannot be changed after a listing is published.</p>
      {:else if isLoadingOrganizations}
        <div class="flex items-center gap-2">
          <span class="loading loading-spinner loading-sm"></span>
          <span class="text-sm">Loading organizations...</span>
        </div>
      {:else if userCoordinatedOrganizations && userCoordinatedOrganizations.length > 0}
        <select class="select" bind:value={selectedOrganizationHash}>
          <option value={undefined}>No organization</option>
          {#each userCoordinatedOrganizations as org}
            <option value={org.original_action_hash}>
              {org.name}
            </option>
          {/each}
        </select>
      {:else}
        <p class="text-sm text-surface-500">
          No organizations available. Only organization coordinators can create requests for
          organizations.
        </p>
      {/if}
    </label>
  </div>

  {#if serviceExchangeGated}
    <p class="alert variant-soft-warning text-sm">
      Create an offer to enable service exchanges: a Service Exchange names a real offer on both
      sides, so publish what you would give in return first.
    </p>
  {/if}

  {#if !isValid && !submitting}
    <p class="text-sm text-surface-600 dark:text-surface-400" data-testid="still-needed">
      Still needed: {stillNeeded.join(', ')}.
    </p>
  {/if}
  <!-- Submit Button -->
  <div class="flex gap-4">
    <button
      type="submit"
      class="variant-filled-primary btn"
      disabled={!isValid || submitting || serviceExchangeGated}
    >
      {#if submitting}
        <span class="loading loading-spinner loading-sm"></span>
      {/if}
      {mode === 'create' ? 'Create Request' : 'Update Request'}
    </button>

    {#if mode === 'create' && shouldShowMockButtons()}
      <button
        type="button"
        class="variant-soft-secondary btn"
        onclick={mockRequest}
        disabled={submitting}
      >
        {#if submitting}
          <span class="loading loading-spinner loading-sm"></span>
        {/if}
        Create Mock Request
      </button>
    {/if}
  </div>
</form>
