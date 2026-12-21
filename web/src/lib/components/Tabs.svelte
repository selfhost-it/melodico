<script lang="ts">
  import { Tabs } from 'bits-ui';
  import type { Snippet } from 'svelte';

  /** Arrows move between tabs. The title variant pins the row below a detail bar. */
  let {
    tabs,
    value = $bindable(tabs[0]?.value),
    label,
    panel,
    trailing,
    variant = 'segmented',
    compact = false
  }: {
    tabs: { value: string; label: string; count?: number }[];
    value?: string;
    label: string;
    panel: Snippet<[string]>;
    trailing?: Snippet<[string]>;
    variant?: 'segmented' | 'title';
    compact?: boolean;
  } = $props();
  const heading = $derived(variant === 'title');
</script>

<Tabs.Root bind:value>
  <div class:heading class:compact>
    <Tabs.List class={heading ? 'titles' : 'tabs-list'} aria-label={label}>
      {#each tabs as t (t.value)}
        <Tabs.Trigger value={t.value} class={heading ? 'title-tab' : 'tabs-trigger'}>
          {t.label}
          {#if t.count !== undefined}<span class="count">{t.count}</span>{/if}
        </Tabs.Trigger>
      {/each}
    </Tabs.List>
    {@render trailing?.(value)}
  </div>
  {#each tabs as t (t.value)}
    <Tabs.Content value={t.value} class="tabs-panel">{@render panel(t.value)}</Tabs.Content>
  {/each}
</Tabs.Root>

<style>
  .heading {
    --covered: 0px;
    position: sticky;
    top: calc(var(--topbar-height) + 64px);
    z-index: 19;
    height: 48px;
    background: var(--bg);
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
  }
  .heading :global(.titles) {
    display: flex;
    gap: 24px;
  }
  .heading :global(.title-tab) {
    height: 44px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: #6b6b75;
    font: 700 30px var(--font-display);
    letter-spacing: var(--tracking-display);
    cursor: pointer;
    transition: font-size 0.32s var(--ease-out);
  }
  .compact :global(.title-tab) {
    font-size: 18px;
    color: var(--text-muted);
  }
  .heading :global(.title-tab[data-state='active']) {
    border-color: var(--accent);
    color: var(--text);
  }
  .count {
    color: var(--text-3);
    background: var(--white-08);
    border-radius: var(--radius-full);
    padding: 2px 9px;
    letter-spacing: 0;
    font: 600 13px/1.45 var(--font-ui);
  }
  @media (max-width: 500px) {
    .heading,
    .heading :global(.titles) {
      gap: 12px;
    }
    .heading :global(.title-tab) {
      gap: 6px;
      font-size: clamp(18px, 5.6vw, 24px);
      color: var(--text-muted);
    }
    .compact :global(.title-tab) {
      font-size: 18px;
    }
    .count {
      padding-inline: 6px;
    }
  }
</style>
