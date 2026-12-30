<script lang="ts">
  import { Tabs } from 'bits-ui';
  import GuideSheet from './GuideSheet.svelte';
  import { providerNames } from '../ai/ai';
  import Icon from '../components/Icon.svelte';
  import type { IconName } from '../components/icons';
  import { m } from '../paraglide/messages';
  import GuidePanel from './GuidePanel.svelte';
  import { guideName } from './guide';
  import { states } from './services';
  import type { connectionsQuery } from './settings';

  // Each trigger owns its dialog, so closing always restores the right focus, even after changing tabs.
  let {
    connections,
    service,
    icon,
    label = m.guide_how()
  }: {
    connections: ReturnType<typeof connectionsQuery>;
    service: string;
    icon?: IconName;
    label?: string;
  } = $props();

  let selected = $state('');
  let mode = $state('compose');
  const services = $derived(
    ['oidc', ...Object.keys(providerNames)].flatMap((name) => {
      const item = connections.data?.find((c) => c.name === name);
      return item ? [item] : [];
    })
  );
  const current = $derived(services.find((c) => c.name === selected));
</script>

<GuideSheet
  title={guideName(selected || service)}
  disabled={!connections.data?.some((item) => item.name === service)}
  onopen={() => {
    selected = service;
    mode = 'compose';
  }}
>
  {#snippet trigger()}
    {#if icon}<Icon name={icon} size={18} />{/if}
    {label}
  {/snippet}
  {#snippet pill()}
    {#if current}
      <span class={['pill', current.state]}>
        <span class="dot"></span>
        {current.state === 'not_configured'
          ? m.connection_not_configured()
          : states[current.state]()}
      </span>
    {/if}
  {/snippet}
  <Tabs.Root bind:value={selected}>
    <Tabs.List class="guide-services" aria-label={m.guide_service()}>
      {#each services as item (item.name)}
        <Tabs.Trigger value={item.name}>
          <span class={['dot', item.state]}></span>
          {item.name === 'oidc' ? m.guide_authentik() : guideName(item.name)}
        </Tabs.Trigger>
      {/each}
    </Tabs.List>
    {#each services as item (item.name)}
      <Tabs.Content value={item.name}>
        {#if item.name === selected}
          <GuidePanel connection={item} {connections} bind:mode />
        {/if}
      </Tabs.Content>
    {/each}
  </Tabs.Root>
</GuideSheet>

<style>
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: flex-start;
    padding: 4px 10px;
    border-radius: var(--radius-full);
    background: var(--white-06);
    color: var(--text-muted);
    font-size: var(--font-size-sm);
    font-weight: 600;
  }
  .ok {
    --dot: var(--success);
  }
  .error {
    --dot: var(--danger);
  }
  .pill.ok {
    color: #a7f3d0;
    background: rgba(52, 211, 153, 0.15);
  }
  .pill.error {
    color: var(--danger-text);
    background: var(--danger-bg);
  }
  .dot {
    width: 6px;
    height: 6px;
    background: var(--dot, #5a5a66);
    border-radius: 50%;
  }
</style>
