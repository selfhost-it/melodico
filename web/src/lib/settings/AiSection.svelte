<script lang="ts">
  import AiCostNote from '../ai/AiCostNote.svelte';
  import { aiQuery, providerNames, setCosts, type AiFunctionName } from '../ai/ai';
  import { formatDayTime } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import AiFunctionRow from './AiFunctionRow.svelte';
  import AiLimits from './AiLimits.svelte';
  import { fromSeconds, type Settings } from './settings';

  /**
   * "AI": no field takes a key, the providers and their state are in
   * "Connessioni". For each configured provider, the tick of the costs; then the provider and model
   * of each function, among those with their costs accepted, and the daily limits.
   */
  let { limits }: { limits: Settings['ai'] } = $props();

  const ai = aiQuery();
  const configured = $derived(ai.data?.providers.filter((p) => p.configured) ?? []);
  const usable = $derived(configured.filter((p) => p.costs));
  const id = $props.id();
  // Deferred to v2: the API keeps these functions, the settings do not show them.
  const v2: AiFunctionName[] = ['track_match', 'smart_from_text'];
  const functions = $derived(ai.data?.functions.filter((fn) => !v2.includes(fn.name)) ?? []);

  function accepted(costs: { by?: string | null; at: number }): string {
    const when = formatDayTime(fromSeconds(costs.at));
    return costs.by
      ? m.settings_ai_costs_by({ who: costs.by, when })
      : m.settings_ai_costs_when({ when });
  }
</script>

<Section title={m.settings_ai()}>
  <p class="muted">{m.settings_ai_privacy()}</p>
  {#if ai.data}
    {#if configured.length === 0}
      <p class="muted">{m.settings_ai_none()}</p>
    {:else}
      <h3>{m.settings_ai_providers()}</h3>
      <ul>
        {#each configured as provider (provider.name)}
          <li>
            <span class="name">{providerNames[provider.name]}</span>
            <label>
              <input
                type="checkbox"
                checked={!!provider.costs}
                aria-describedby="{id}-{provider.name}"
                onchange={(event) => setCosts(provider.name, event.currentTarget.checked)}
              />
              {m.settings_ai_costs()}
            </label>
            <AiCostNote id="{id}-{provider.name}" />
            {#if provider.costs}<p class="muted">{accepted(provider.costs)}</p>{/if}
          </li>
        {/each}
      </ul>
      <h3>{m.settings_ai_functions()}</h3>
      {#if usable.length === 0}<p class="muted">{m.settings_ai_no_provider()}</p>{/if}
      {#each functions as fn (fn.name)}
        <AiFunctionRow {fn} providers={usable} />
      {/each}
    {/if}
  {:else if ai.isError}
    <p class="muted">{m.settings_ai_failed()}</p>
  {/if}
  <AiLimits {limits} />
</Section>

<style>
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  h3,
  p {
    margin: 0;
  }

  /* A subheading: above the 14 px text and the 13 px labels of the fields. */
  h3 {
    font-size: var(--font-size-xl);
  }

  .name {
    font-weight: 600;
  }

  label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  input {
    width: 20px;
    height: 20px;
    accent-color: var(--accent);
  }

  .muted {
    color: var(--text-muted);
  }
</style>
