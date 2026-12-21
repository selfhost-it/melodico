<script lang="ts">
  import { tick } from 'svelte';
  import { providerNames, setCosts, type AiProvider, type AiProviderName } from '../ai/ai';
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import { formatDayTime } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { fromSeconds } from './settings';

  let { providers }: { providers: AiProvider[] } = $props();
  const configured = $derived(providers.filter((p) => p.configured));
  const others = $derived(providers.filter((p) => !p.configured).map((p) => providerNames[p.name]));
  let confirming = $state<AiProviderName | null>(null);
  let acknowledged = $state(false);
  let busy = $state(false);
  let checkbox = $state<HTMLInputElement>();
  let trigger: HTMLButtonElement;

  function accepted(costs: NonNullable<AiProvider['costs']>) {
    const when = formatDayTime(fromSeconds(costs.at));
    return costs.by
      ? m.settings_ai_costs_by({ who: costs.by, when })
      : m.settings_ai_costs_when({ when });
  }

  function cancel() {
    confirming = null;
    trigger.focus();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.stopPropagation();
      cancel();
    }
  }

  async function save(name: AiProviderName, on: boolean) {
    if (busy || (on && (!acknowledged || confirming !== name))) return;
    cancel();
    busy = true;
    await setCosts(name, on);
    busy = false;
  }

  async function toggle(provider: AiProvider, button: HTMLButtonElement) {
    if (busy) return;
    trigger = button;
    if (provider.costs) return save(provider.name, false);
    if (confirming === provider.name) return cancel();
    confirming = provider.name;
    acknowledged = false;
    await tick();
    checkbox?.focus();
  }
</script>

{#if !configured.length}
  <p>{m.settings_ai_none()}</p>
{:else}
  <ul>
    {#each configured as provider (provider.name)}
      {@const name = providerNames[provider.name]}
      {@const on = !!provider.costs}
      <li class:active={on}>
        <div class="top">
          <span class="icon"><Icon name="sparkles" size={18} /></span>
          <div class="name">
            <strong>{name}</strong>
            <div class="chips">
              <span>{m.ai_text_chip()}</span>
              {#if provider.images}<span>{m.ai_image_chip()}</span>{/if}
            </div>
          </div>
          <div class="control">
            {on ? m.service_active() : m.service_off()}
            <button
              type="button"
              class="switch"
              role="switch"
              aria-checked={on}
              aria-disabled={busy}
              data-state={on ? 'checked' : 'unchecked'}
              aria-label={on ? m.ai_disable({ provider: name }) : m.ai_enable({ provider: name })}
              onclick={(event) => toggle(provider, event.currentTarget)}
            >
              <span class="switch-thumb"></span>
            </button>
          </div>
        </div>
        <p>{on ? m.ai_cost_on() : m.ai_cost_off()}</p>
        {#if provider.costs}
          <p class="accepted">{accepted(provider.costs)}</p>
        {:else if confirming === provider.name}
          <fieldset>
            <legend>{m.ai_before({ provider: name })}</legend>
            <label>
              <input type="checkbox" bind:this={checkbox} bind:checked={acknowledged} {onkeydown} />
              {m.settings_ai_costs({ provider: name })}
            </label>
            <div class="actions">
              <Button {onkeydown} onclick={cancel}>{m.cancel()}</Button>
              <Button
                {onkeydown}
                variant="primary"
                disabled={!acknowledged}
                onclick={() => save(provider.name, true)}
              >
                {m.ai_activate()}
              </Button>
            </div>
          </fieldset>
        {/if}
      </li>
    {/each}
  </ul>
{/if}
{#if others.length}
  <p class="others">{m.ai_others({ names: others.join(', ') })}</p>
{/if}

<style>
  p {
    color: var(--text-muted);
    margin: 0;
  }
  ul {
    display: grid;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: 14px var(--space-4);
    border-radius: var(--radius-3xl);
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--white-07);
    overflow-wrap: anywhere;
  }
  .active {
    background: color-mix(in srgb, var(--accent) 5%, var(--surface-raised));
    border-color: color-mix(in srgb, var(--accent) 25%, transparent);
  }
  li p {
    font-size: var(--font-size-sm);
  }
  .accepted,
  .others {
    color: var(--text-subtle);
  }
  .others {
    font-size: var(--font-size-md);
  }
  .top,
  .control {
    display: flex;
    gap: var(--space-3);
    align-items: center;
  }
  .top {
    flex-wrap: wrap;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-lg);
    color: var(--text-subtle);
    background: var(--surface-elevated);
  }
  .control {
    margin-left: auto;
    font-size: var(--font-size-md);
    font-weight: 600;
    color: var(--text-subtle);
  }
  .active .control,
  .active .icon {
    color: var(--accent);
  }
  .name {
    flex: 1 1 150px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }
  .chips span {
    padding: 3px 10px;
    color: var(--text-3);
    font-size: var(--font-size-sm);
    font-weight: 600;
    background: var(--white-06);
    border-radius: var(--radius-full);
  }
  fieldset {
    margin: 0;
    min-width: 0;
    padding: 14px;
    border: 1px solid rgba(242, 193, 78, 0.35);
    background: var(--surface-field);
    border-radius: var(--radius-xl);
  }
  legend {
    font-weight: 600;
  }
  label,
  .actions {
    display: flex;
    gap: 10px;
  }
  label {
    cursor: pointer;
  }
  input {
    flex: none;
    width: 20px;
    height: 20px;
    margin: 0;
    accent-color: var(--accent);
  }
  .actions {
    justify-content: flex-end;
    flex-wrap: wrap;
    margin-top: var(--space-3);
  }
</style>
