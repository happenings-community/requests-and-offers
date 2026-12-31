<script lang="ts">
  import { escapeHtml } from '$lib/utils/safe-html';
  import { goto } from '$app/navigation';
  import { FileDropzone, Avatar, getModalStore } from '@skeletonlabs/skeleton';
  import type { ModalComponent, ModalSettings } from '@skeletonlabs/skeleton';
  import organizationsStore from '$lib/stores/organizations.store.svelte';
  import { loadMocks } from '$lib/utils/load-mocks';
  import { shouldShowMockButtons } from '$lib/services/devFeatures.service';
  import type { OrganizationInDHT } from '$lib/types/holochain';
  import AlertModal from '$lib/components/shared/dialogs/AlertModal.svelte';
  import ConfirmModal from '$lib/components/shared/dialogs/ConfirmModal.svelte';
  import MarkdownToolbar from '$lib/components/shared/MarkdownToolbar.svelte';
  import type { AlertModalMeta, ConfirmModalMeta } from '$lib/types/ui';
  import type { ActionHash } from '@holochain/client';
  import { encodeHashToBase64 } from '@holochain/client';
  import { runEffect } from '$lib/utils/effect';
  import type { Record as HcRecord } from '@holochain/client';
  import { paths } from '$lib/paths';

  type Props = {
    mode: 'create' | 'edit';
    organization?: OrganizationInDHT & {
      original_action_hash?: ActionHash;
    };
    onSubmit?: (organization: OrganizationInDHT) => Promise<void>;
    onDelete?: () => Promise<void>;
    onMockCreated?: (orgActionHash: ActionHash) => Promise<void>;
  };

  const { mode = 'create', organization, onSubmit, onDelete, onMockCreated }: Props = $props();

  // Modal setup
  const alertModalComponent: ModalComponent = { ref: AlertModal };
  const modalStore = getModalStore();
  const alertModal = (meta: AlertModalMeta): ModalSettings => ({
    type: 'component',
    component: alertModalComponent,
    meta
  });
  const confirmModalComponent: ModalComponent = { ref: ConfirmModal };

  // Form state
  let form: HTMLFormElement | undefined = $state();
  let organizationLogo: Blob | null = $state(null);
  let files: FileList | undefined = $state();
  let fileMessage: string = $state('');
  let isChanged = $state(mode === 'create');
  let isLoading = $state(false);
  let error = $state<string | null>(null);

  // Form fields
  let formName = $state(organization?.name || '');
  let formDescription = $state(organization?.description || '');
  let descriptionTextarea: HTMLTextAreaElement | undefined = $state(undefined);
  let formAlsoKnownAs = $state(organization?.also_known_as || '');
  let formEmail = $state(organization?.email || '');
  let formLocation = $state(organization?.location || '');
  let formUrls = $state(organization?.urls?.join(', ') || '');

  const welcomeAndNextStepsMessage = (name: string) => `
    <img src="/hAppeningsCIClogo.png" alt="hAppenings Community Logo" class="w-28" />
    <h2 class="text-center text-xl font-semibold">Your organization has been created!</h2>
    <p class="text-center text-lg">Your organization ${name}, has been successfully created!</p>
    <div class="space-y-4">
      <div class="rounded-lg border-l-4 border-primary-400 p-4">
        <h3 class="text-primary-400 text-lg font-bold">Your Role as Exchange Coordinator</h3>
        <p class="mt-2 text-sm text-left">
          As the <strong>Exchange Coordinator</strong> for ${name}, you'll be responsible for:
        </p>
        <ul class="mt-2 list-disc space-y-1 pl-5 text-left text-sm">
          <li>Managing your organization's requests and offers within the network</li>
          <li>Coordinating activities and ensuring smooth transactions</li>
          <li>Representing your organization in community activities and partnerships</li>
          <li>Maintaining accurate organization information and member management</li>
        </ul>
      </div>
      <div class="rounded-lg border-l-4 border-blue-500 p-4">
        <h3 class="text-tertiary-500 text-lg font-bold">Important Next Steps:</h3>
        <ul class="mt-2 list-disc space-y-2 pl-5 text-left">
          <li>A network administrator will review your organization.</li>
          <li>If they need to know more about it, they will ask you here, in the app.</li>
          <li>Once they accept it, your organization's status reads "accepted".</li>
        </ul>
      </div>
      <p class="text-sm">
        Once accepted, you'll gain full access to participate in our vibrant community and start coordinating meaningful activities!
      </p>
    </div>`;

  // Initialize logo if editing
  $effect(() => {
    if (mode === 'edit' && organization?.logo) {
      organizationLogo = new Blob([organization.logo as BlobPart]);
    }
  });

  async function onLogoFileChange() {
    fileMessage = `${files![0].name}`;
    organizationLogo = new Blob([new Uint8Array(await files![0].arrayBuffer())]);
    isChanged = true;
  }

  function removeOrganizationLogo() {
    isChanged = true;
    organizationLogo = null;
    fileMessage = '';
    const logoInput = form!.querySelector('input[name="logo"]') as HTMLInputElement;
    if (logoInput) {
      logoInput.value = '';
    }
  }

  async function mockOrganization() {
    isLoading = true;
    error = null;
    try {
      const { createMockedOrganizations } = await loadMocks();
      let org: OrganizationInDHT = (await createMockedOrganizations())[0];

      const record = await runEffect(organizationsStore.createOrganization(org));
      const orgActionHash = record.signed_action.hashed.hash;

      const organization = await runEffect(organizationsStore.getLatestOrganization(orgActionHash));

      if (onMockCreated) {
        await onMockCreated(orgActionHash);
      }

      modalStore.trigger(
        alertModal({
          id: 'welcome-and-next-steps',
          message: welcomeAndNextStepsMessage(escapeHtml(organization?.name || '')),
          confirmLabel: 'Got it'
        })
      );

      const orgId = encodeHashToBase64(orgActionHash);
      goto(paths.organizationDetail(orgId));
    } catch (err) {
      error = 'Failed to create mocked organization';
      console.error('Mocked organization creation error:', err);
    } finally {
      isLoading = false;
    }
  }

  async function handleDelete() {
    if (!organization) return;

    try {
      // Confirm deletion
      const confirmed = await new Promise<boolean>((resolve) => {
        modalStore.trigger({
          type: 'component',
          component: confirmModalComponent,
          meta: {
            id: 'delete-organization',
            message: `Withdraw your proposal for <b>${escapeHtml(formName)}</b>? This cannot be undone; you can propose it again.`,
            confirmLabel: 'Withdraw',
            cancelLabel: 'Cancel'
          } as ConfirmModalMeta,
          response: (r: boolean) => resolve(r)
        });
      });

      if (!confirmed) return;

      isLoading = true;

      if (onDelete) {
        await onDelete();
      }
    } catch (e) {
      console.error('Error deleting organization:', e);
      error = 'Failed to delete organization';
    } finally {
      isLoading = false;
    }
  }

  async function submitForm(event: SubmitEvent) {
    event.preventDefault();
    isLoading = true;
    error = null;

    try {
      const data = new FormData(event.target as HTMLFormElement);
      const logoBuffer = await (data.get('logo') as File).arrayBuffer();
      const logo = new Uint8Array(logoBuffer);

      // Parse URLs from comma-separated string
      const urls = formUrls
        .split(',')
        .map((url) => url.trim())
        .filter(Boolean);

      const organizationData: OrganizationInDHT = {
        name: formName,
        description: formDescription,
        also_known_as: formAlsoKnownAs.trim() || null,
        email: formEmail,
        location: formLocation,
        urls,
        logo: logo.byteLength > 0 ? logo : mode === 'edit' ? organization?.logo : undefined
      };

      if (onSubmit) {
        await onSubmit(organizationData);
      } else {
        // Default behavior if no onSubmit provided
        if (mode === 'create') {
          const record: HcRecord = await runEffect(
            organizationsStore.createOrganization(organizationData)
          );
          const orgId = encodeHashToBase64(record.signed_action.hashed.hash);
          goto(paths.organizationDetail(orgId));
        } else if (mode === 'edit' && organization?.original_action_hash) {
          const updatedOrganization = await runEffect(
            organizationsStore.updateOrganization(
              organization.original_action_hash,
              organizationData
            )
          );
          modalStore.trigger(
            alertModal({
              id: 'welcome-and-next-steps',
              message: welcomeAndNextStepsMessage(escapeHtml(updatedOrganization?.name || '')),
              confirmLabel: 'Got it'
            })
          );
          goto(paths.organizations());
        }
      }

      // Reset form if creating
      if (mode === 'create') {
        form?.reset();
        organizationLogo = null;
        fileMessage = '';
        isChanged = false;
      }
    } catch (err) {
      error = err instanceof Error ? err.message : `Failed to ${mode} organization`;
      console.error(`Organization ${mode} error:`, err);
    } finally {
      isLoading = false;
    }
  }
</script>

<form
  class="flex flex-col gap-4"
  enctype="multipart/form-data"
  onsubmit={submitForm}
  bind:this={form}
  oninput={() => (isChanged = true)}
>
  {#if error}
    <div class="alert variant-filled-error">
      <p>{error}</p>
      <button
        class="variant-soft btn btn-sm"
        onclick={() => {
          error = null;
        }}
      >
        Dismiss
      </button>
    </div>
  {/if}

  {#if mode === 'create'}
    <p>*required fields</p>
  {/if}

  <label class="label">
    <span>Organisation name{mode === 'create' ? '*' : ''}</span>
    <input
      class="input"
      type="text"
      name="name"
      bind:value={formName}
      readonly={mode === 'edit'}
      required
    />
    <span class="text-sm opacity-70">
      {#if mode === 'create'}
        The organisation's official name. It cannot be changed once proposed; to correct it before
        approval, withdraw the proposal and propose again.
      {:else}
        The official name never changes. A new name is a new organisation.
      {/if}
    </span>
  </label>

  <label class="label">
    <span>Also known as / Trading as</span>
    <input
      class="input"
      type="text"
      name="alsoKnownAs"
      bind:value={formAlsoKnownAs}
      placeholder="Another name the organisation goes by (optional)"
    />
  </label>

  <label class="label">
    <span>Email*</span>
    <input class="input" type="email" name="email" bind:value={formEmail} required />
  </label>

  <label class="label">
    <span
      >Vision/Mission* <span class="text-sm">({formDescription.length}/1000 characters)</span></span
    >
    <MarkdownToolbar
      textarea={descriptionTextarea}
      value={formDescription}
      onchange={(v) => (formDescription = v)}
    />
    <textarea
      class="textarea rounded-t-none"
      name="description"
      rows="6"
      bind:this={descriptionTextarea}
      bind:value={formDescription}
      placeholder="Describe your organization's vision and mission... (Markdown supported)"
      maxlength="1000"
      required
    ></textarea>
  </label>

  <div class="space-y-2">
    <label class="label space-y-2">
      <span>Organization Logo</span>
      <FileDropzone name="logo" accept="image/*" bind:files onchange={onLogoFileChange} />
      <div class="mt-2 flex items-center gap-2">
        {#if fileMessage}
          <span class="text-sm">{fileMessage}</span>
        {/if}
        <button type="button" class="variant-soft btn btn-sm" onclick={removeOrganizationLogo}>
          Remove
        </button>
      </div>
    </label>

    {#if organizationLogo}
      <div class="mt-4">
        <Avatar src={URL.createObjectURL(organizationLogo)} width="w-32" />
      </div>
    {/if}
  </div>

  <label class="label">
    <span>URLs (comma-separated)</span>
    <input
      class="input"
      type="text"
      name="urls"
      placeholder="website, x, github, other..."
      bind:value={formUrls}
    />
  </label>

  <label class="label">
    <span>Location*</span>
    <input class="input" type="text" name="location" bind:value={formLocation} required />
  </label>

  {#if mode === 'create'}
    <p
      class="text-sm text-surface-600 dark:text-surface-300"
      data-testid="organization-review-note"
    >
      Administrators review each new organization before it appears in the Organizations list. Until
      then, its page shows it as pending.
    </p>
  {/if}

  <div class="flex gap-4">
    <button type="submit" class="variant-filled-primary btn" disabled={!isChanged || isLoading}>
      {#if isLoading}
        <span class="loading loading-spinner loading-sm"></span>
      {/if}
      {mode === 'create' ? 'Create' : 'Save'} Organization
    </button>

    {#if mode === 'create' && shouldShowMockButtons()}
      <button
        type="button"
        class="variant-filled-tertiary btn"
        onclick={mockOrganization}
        disabled={isLoading}
      >
        Create Mocked Organization
      </button>
    {:else if onDelete}
      <button
        type="button"
        class="variant-filled-error btn"
        onclick={handleDelete}
        disabled={isLoading}
      >
        {#if isLoading}
          <span class="loading loading-spinner loading-sm"></span>
        {/if}
        Withdraw proposal
      </button>
    {/if}
  </div>
</form>
