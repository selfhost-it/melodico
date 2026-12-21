<script lang="ts">
  import { Dialog, Tabs } from 'bits-ui';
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

<Dialog.Root
  onOpenChange={(open) => {
    if (open) {
      selected = service;
      mode = 'compose';
    }
  }}
>
  <Dialog.Trigger
    class="btn btn-secondary guide-trigger"
    disabled={!connections.data?.some((item) => item.name === service)}
  >
    {#if icon}<Icon name={icon} size={18} />{/if}
    {label}
  </Dialog.Trigger>
  <Dialog.Portal>
    <Dialog.Overlay class="guide-overlay" />
    <Dialog.Content class="guide-drawer">
      <header>
        <div>
          <Dialog.Description class="guide-eyebrow">{m.guide_title()}</Dialog.Description>
          <Dialog.Title class="guide-title">{guideName(selected)}</Dialog.Title>
          {#if current}
            <span class={['pill', current.state]}>
              <span class="dot"></span>
              {current.state === 'not_configured'
                ? m.connection_not_configured()
                : states[current.state]()}
            </span>
          {/if}
        </div>
        <Dialog.Close class="btn btn-icon" aria-label={m.close()}>
          <Icon name="close" size={18} />
        </Dialog.Close>
      </header>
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
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<style>
  :global(.guide-trigger) {
    min-height: 36px;
    padding: 0 14px;
    font-size: var(--font-size-md);
  }
  :global(.guide-overlay) {
    position: fixed;
    inset: 0;
    z-index: 84;
    background: rgba(0, 0, 0, 0.55);
  }
  :global(.guide-drawer) {
    position: fixed;
    inset: 0 0 0 auto;
    z-index: 85;
    box-sizing: border-box;
    overflow-y: auto;
    overscroll-behavior: contain;
    width: min(600px, 100%);
    padding: 28px 36px;
    border-left: 1px solid var(--white-08);
    background: var(--surface-raised);
    box-shadow: var(--shadow-dialog);
  }
  @media (max-width: 599px) {
    :global(.guide-drawer) {
      padding: 24px 16px;
    }
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: var(--space-3);
    margin-bottom: 22px;
  }
  header div {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  header :global(.btn) {
    flex: none;
    background: var(--white-06);
    width: 40px;
    min-height: 40px;
  }
  :global(.guide-eyebrow) {
    margin: 0;
    font-weight: 600;
    font-size: var(--font-size-sm);
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--text-subtle);
  }
  :global(.guide-title) {
    margin: 0;
    font: 700 1.75rem/1.1 var(--font-display);
    letter-spacing: var(--tracking-display);
    overflow-wrap: anywhere;
  }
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
  :global(.guide-services) {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-bottom: 22px;
  }
  :global(.guide-drawer [role='tab']) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text-2);
    font: 600 var(--font-size-sm)/1.4 var(--font-ui);
    cursor: pointer;
  }
  :global(.guide-services [role='tab']) {
    min-height: 32px;
    border: 1px solid var(--white-18);
  }
  :global(.guide-drawer [role='tab'][aria-selected='true']) {
    color: var(--on-accent);
    background: var(--text);
  }
</style>
