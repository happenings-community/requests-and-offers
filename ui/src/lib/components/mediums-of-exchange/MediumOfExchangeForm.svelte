<script lang="ts">
  import { untrack } from 'svelte';
  import type {
    UIMediumOfExchange,
    MediumOfExchangeInDHT
  } from '$lib/schemas/mediums-of-exchange.schemas';
  import mediumsOfExchangeStore from '$lib/stores/mediums_of_exchange.store.svelte';
  import { runEffect } from '$lib/utils/effect';
  import { shouldShowMockButtons } from '$lib/services/devFeatures.service';
  import { loadMocks } from '$lib/utils/load-mocks';

  type Props = {
    mediumOfExchange?: UIMediumOfExchange | null;
    mode?: 'create' | 'suggest' | 'edit';
    onSubmitSuccess?: (result: UIMediumOfExchange) => void;
    onCancel?: () => void;
  };

  let {
    mediumOfExchange = null,
    mode = 'create',
    onSubmitSuccess = () => {},
    onCancel = () => {}
  }: Props = $props();

  // The fields are a draft the member edits: each is seeded once, from the values at mount.
  const initialMedium = untrack(() => mediumOfExchange);

  // Simple form state management (bypassing composable for now)
  let code = $state(initialMedium?.code ?? '');
  let name = $state(initialMedium?.name ?? '');
  let exchangeType = $state<'base' | 'currency'>(initialMedium?.exchange_type ?? 'currency');
  let isSubmitting = $state(false);
  let errors = $state({} as Record<string, string>);

  const isValid = $derived(
    code.trim() !== '' && name.trim() !== '' && Object.keys(errors).length === 0
  );

  async function handleSubmit(event: Event) {
    event.preventDefault();
    isSubmitting = true;
    errors = {};

    try {
      const input: MediumOfExchangeInDHT = {
        code: code.trim(),
        name: name.trim(),
        exchange_type: exchangeType
      };

      let result: UIMediumOfExchange;

      if (mode === 'edit') {
        if (!mediumOfExchange?.original_action_hash || !mediumOfExchange?.previous_action_hash) {
          throw new Error('Medium of exchange data is missing for update.');
        }

        console.log('Update params:', {
          originalActionHash: mediumOfExchange.original_action_hash,
          previousActionHash: mediumOfExchange.previous_action_hash,
          input
        });

        const record = await runEffect(
          mediumsOfExchangeStore.updateMediumOfExchange(
            mediumOfExchange.original_action_hash, // The original action hash from when it was first created
            mediumOfExchange.previous_action_hash, // The current action hash (previous version)
            input
          )
        );

        console.log('Update record result:', record);

        // Use the original action hash to get the latest version
        const updatedMoE = await runEffect(
          mediumsOfExchangeStore.getLatestMediumOfExchangeRecord(
            mediumOfExchange.original_action_hash
          )
        );
        if (!updatedMoE) throw new Error('Could not retrieve updated medium of exchange.');
        result = updatedMoE;
      } else {
        const record = await runEffect(mediumsOfExchangeStore.suggestMediumOfExchange(input));
        const newMoE = await runEffect(
          mediumsOfExchangeStore.getMediumOfExchange(record.signed_action.hashed.hash)
        );
        if (!newMoE) throw new Error('Could not retrieve created medium of exchange.');
        result = newMoE;
      }

      onSubmitSuccess(result);
    } catch (err) {
      console.error(`Failed to ${mode} medium of exchange:`, err);
      errors.form = err instanceof Error ? err.message : 'An unknown error occurred.';
    } finally {
      isSubmitting = false;
    }
  }

  /**
   * Creates a mocked medium of exchange with realistic data
   */
  async function handleMockSubmit(event: Event) {
    event.preventDefault();
    isSubmitting = true;
    errors = {};

    try {
      const { createMockedMediumOfExchange, createSuggestedMockedMediumOfExchange } =
        await loadMocks();
      const mockedMedium =
        mode === 'suggest'
          ? createSuggestedMockedMediumOfExchange()
          : createMockedMediumOfExchange();

      // Update form state with mocked data
      code = mockedMedium.code;
      name = mockedMedium.name;
      exchangeType = mockedMedium.exchange_type;

      // Submit the mocked data
      const record = await runEffect(mediumsOfExchangeStore.suggestMediumOfExchange(mockedMedium));

      // Convert record to UIMediumOfExchange for callback
      const uiMedium: UIMediumOfExchange = {
        original_action_hash: record.signed_action.hashed.hash,
        previous_action_hash: record.signed_action.hashed.hash,
        code: mockedMedium.code,
        name: mockedMedium.name,
        description: mockedMedium.description,
        resourceSpecHreaId: mockedMedium.resource_spec_hrea_id,
        exchange_type: mockedMedium.exchange_type,
        status: 'pending',
        createdAt: new Date()
      };

      onSubmitSuccess(uiMedium);
    } catch (err) {
      console.error(`Failed to ${mode} mocked medium of exchange:`, err);
      errors.form = err instanceof Error ? err.message : 'An unknown error occurred.';
    } finally {
      isSubmitting = false;
    }
  }
</script>

<form onsubmit={handleSubmit} class="space-y-6">
  <div class="card p-6">
    <header class="card-header">
      <h2 class="h2 text-2xl font-bold">
        {#if mode === 'create'}
          Create New Medium of Exchange
        {:else if mode === 'suggest'}
          Suggest New Medium of Exchange
        {:else}
          Edit Medium of Exchange
        {/if}
      </h2>
      <p class="text-surface-600 dark:text-surface-300">
        {#if mode === 'suggest'}
          Your suggestion will be reviewed by an administrator.
        {:else}
          Add a kind of exchange, or a currency people can pay in.
        {/if}
      </p>
    </header>

    <section class="p-4">
      <div class="space-y-4">
        <!-- Exchange Type Selection -->
        <div class="space-y-3">
          <fieldset>
            <legend class="text-lg font-semibold"
              >Exchange Type <span class="text-error-500">*</span></legend
            >

            <div class="grid grid-cols-1 gap-3 md:grid-cols-2">
              <!-- Base Option -->
              <label
                class="card cursor-pointer p-4 transition-colors"
                class:variant-soft-primary={exchangeType === 'base'}
                class:variant-ghost-surface={exchangeType !== 'base'}
                for="type-base"
              >
                <div class="flex items-start gap-3">
                  <input
                    type="radio"
                    id="type-base"
                    name="exchange-type"
                    value="base"
                    bind:group={exchangeType}
                    class="radio mt-1"
                  />
                  <div class="flex-1">
                    <h4 class="h4 font-semibold text-primary-600 dark:text-primary-300">
                      Base Category
                    </h4>
                    <p class="text-sm text-surface-600 dark:text-surface-200">
                      A kind of exchange, not a unit of value.
                    </p>
                    <div class="mt-2 text-xs text-surface-500 dark:text-surface-200">
                      Time Banking, Skill Exchange, Favour Exchange, Free / Pay it Forward, Local
                      Currency
                    </div>
                  </div>
                </div>
              </label>

              <!-- Currency Option -->
              <label
                class="card cursor-pointer p-4 transition-colors"
                class:variant-soft-secondary={exchangeType === 'currency'}
                class:variant-ghost-surface={exchangeType !== 'currency'}
                for="type-currency"
              >
                <div class="flex items-start gap-3">
                  <input
                    type="radio"
                    id="type-currency"
                    name="exchange-type"
                    value="currency"
                    bind:group={exchangeType}
                    class="radio mt-1"
                  />
                  <div class="flex-1">
                    <h4 class="h4 font-semibold text-secondary-600 dark:text-secondary-400">
                      Specific Currency
                    </h4>
                    <p class="text-sm text-surface-600 dark:text-surface-200">
                      A named unit people pay in, under one of those kinds.
                    </p>
                    <div class="mt-2 text-xs text-surface-500 dark:text-surface-200">
                      GBP, EUR, a time-bank hour (HRS), a local currency such as the Brixton Pound
                    </div>
                  </div>
                </div>
              </label>
            </div>
          </fieldset>
        </div>
        <label class="label">
          <span>
            {exchangeType === 'base' ? 'Category Code' : 'Currency Code'}
            <span class="text-error-500">*</span>
          </span>
          <input
            class="input"
            class:input-error={errors.code}
            placeholder={exchangeType === 'base'
              ? 'e.g., LOCAL, TIME, SKILL, BARTER'
              : 'e.g., USD, EUR, BTC, HOURS'}
            bind:value={code}
            required
            maxlength="15"
          />
          {#if errors.code}
            <p class="mt-1 text-sm text-error-500">{errors.code}</p>
          {:else}
            <p class="mt-1 text-sm text-surface-500 dark:text-surface-300">
              {exchangeType === 'base'
                ? 'Enter a short category code (3-15 characters).'
                : 'Enter the standard currency code (3-15 characters).'}
            </p>
          {/if}
        </label>

        <label class="label">
          <span>Display Name <span class="text-error-500">*</span></span>
          <input
            class="input"
            class:input-error={errors.name}
            placeholder={exchangeType === 'base'
              ? 'e.g., Time Banking, Skill Exchange, Local Currency'
              : 'e.g., Pound Sterling, Euro, Time-bank hour'}
            bind:value={name}
            required
            maxlength="100"
          />
          {#if errors.name}
            <p class="mt-1 text-sm text-error-500">{errors.name}</p>
          {:else}
            <p class="mt-1 text-sm text-surface-500 dark:text-surface-300">
              Enter the full display name for this {exchangeType === 'base'
                ? 'category'
                : 'currency'}.
            </p>
          {/if}
        </label>

        {#if errors.form}
          <div class="alert variant-filled-error">
            <div class="alert-message">
              <h3 class="h3">Error</h3>
              <p>{errors.form}</p>
            </div>
          </div>
        {/if}
      </div>
    </section>

    <footer
      class="card-footer flex items-center justify-end gap-2 border-t border-surface-200 p-4 dark:border-surface-700"
    >
      <button
        type="button"
        class="variant-soft btn"
        onclick={() => onCancel()}
        disabled={isSubmitting}
      >
        Cancel
      </button>

      {#if (mode === 'create' || mode === 'suggest') && shouldShowMockButtons()}
        <button
          type="button"
          class="variant-soft-secondary btn"
          onclick={handleMockSubmit}
          disabled={isSubmitting}
        >
          {#if isSubmitting}
            <span class="loading loading-spinner loading-sm"></span>
            Submitting...
          {:else}
            Create Mock {mode === 'suggest' ? 'Suggestion' : 'Medium of Exchange'}
          {/if}
        </button>
      {/if}

      <button type="submit" class="variant-filled-primary btn" disabled={!isValid || isSubmitting}>
        {#if isSubmitting}
          <span class="loading loading-spinner loading-sm"></span>
          Submitting...
        {:else if mode === 'create'}
          Create Medium of Exchange
        {:else if mode === 'suggest'}
          Suggest Medium of Exchange
        {:else}
          Save Changes
        {/if}
      </button>
    </footer>
  </div>
</form>
