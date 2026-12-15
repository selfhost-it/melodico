<script lang="ts">
  import { untrack } from 'svelte';
  import {
    clearFunction,
    functionNames,
    modelsQuery,
    providerNames,
    setFunction,
    type AiFunction,
    type AiProvider,
    type AiProviderName
  } from '../ai/ai';
  import Select from '../components/Select.svelte';
  import { m } from '../paraglide/messages';

  /**
   * A function of the AI with its provider and model. Only the providers with their costs accepted
   * are offered, and for the cover image only those that make images; the models come from the
   * provider when it is picked.
   */
  let { fn, providers }: { fn: AiFunction; providers: AiProvider[] } = $props();

  let provider = $state<AiProviderName | ''>(untrack(() => fn.provider ?? ''));
  const models = modelsQuery(
    () => provider || null,
    () => fn.image
  );
  const providerItems = $derived([
    { value: '', label: m.settings_ai_off() },
    ...providers
      .filter((p) => !fn.image || p.images)
      .map((p) => ({ value: p.name, label: providerNames[p.name] }))
  ]);
  const model = $derived(fn.provider === provider ? (fn.model ?? '') : '');
  const modelItems = $derived(
    [...new Set([...(model ? [model] : []), ...(models.data ?? [])])].map((id) => ({
      value: id,
      label: id
    }))
  );

  function pickProvider(value: string) {
    provider = value as AiProviderName | '';
    if (!provider && fn.provider) void clearFunction(fn.name);
  }

  function pickModel(value: string) {
    if (provider && value) void setFunction(fn.name, provider, value);
  }
</script>

<div class="row" role="group" aria-label={functionNames[fn.name]()}>
  <span class="name">{functionNames[fn.name]()}</span>
  <div class="choices">
    <Select
      label={m.settings_ai_provider()}
      items={providerItems}
      value={provider}
      onchange={pickProvider}
    />
    {#if provider}
      {#if models.isError}
        <p class="error">{m.settings_ai_models_failed()} {models.error.message}</p>
      {:else}
        <Select
          label={m.settings_ai_model()}
          items={modelItems}
          value={model}
          placeholder={m.settings_ai_pick_model()}
          onchange={pickModel}
        />
      {/if}
    {/if}
  </div>
</div>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .name {
    font-weight: 600;
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .error {
    margin: 0;
    color: var(--danger-text);
  }
</style>
