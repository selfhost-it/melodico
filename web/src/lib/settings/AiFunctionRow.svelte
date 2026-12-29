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

  let choice = $state<AiProviderName | ''>(untrack(() => fn.provider ?? ''));
  // Turning a provider off keeps the server assignment but removes it from both menus.
  const provider = $derived(
    providers.some((p) => p.name === choice && (!fn.image || p.images)) ? choice : ''
  );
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
  // The saved assignment is separate from the current Google text catalog. Keep it on the
  // server until the admin changes it, but never offer it as a choice based on the setting alone.
  const googleText = $derived(provider === 'google' && !fn.image);
  const missing = $derived(
    googleText && model !== '' && models.isSuccess && !models.data.includes(model)
  );
  const modelItems = $derived(
    [...new Set([...(model && !googleText ? [model] : []), ...(models.data ?? [])])].map((id) => ({
      value: id,
      label: id
    }))
  );

  function pickProvider(value: string) {
    choice = value as AiProviderName | '';
    if (!choice && fn.provider) void clearFunction(fn.name);
  }

  function pickModel(value: string) {
    if (provider && value) void setFunction(fn.name, provider, value);
  }
</script>

<div class="row" role="group" aria-label={functionNames[fn.name]()}>
  <div>
    <span class="name">{functionNames[fn.name]()}</span>
    <p>{fn.image ? m.ai_image_hint() : m.ai_prompt_hint()}</p>
  </div>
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
      {:else if googleText && models.isSuccess && !modelItems.length}
        {#if !missing}<p role="status">{m.settings_google_no_text_models()}</p>{/if}
      {:else}
        <Select
          label={m.settings_ai_model()}
          items={modelItems}
          value={missing ? '' : model}
          placeholder={m.settings_ai_pick_model()}
          onchange={pickModel}
        />
      {/if}
    {/if}
  </div>
  {#if missing}
    <p class="error" role="status">{m.settings_google_text_model_missing({ model })}</p>
  {/if}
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

  p {
    margin: 2px 0 0;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
  .choices,
  .choices :global(.select) {
    max-width: 100%;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .error {
    overflow-wrap: anywhere;
    margin: 0;
    color: var(--danger-text);
  }
</style>
