<script lang="ts">
  import { goto } from '$app/navigation';
  import { Tabs } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { countLabel, issueCounts } from './storage/issues';
  import { meQuery } from '../shell/session';
  import { settingsHref, tabs, type Tab } from './tabs';

  let {
    tab,
    count,
    warning,
    children
  }: {
    tab: Tab;
    count?: number;
    warning: boolean;
    children: Snippet;
  } = $props();

  const me = meQuery();
  const issues = issueCounts(() => me.data);
  const labels = $derived({
    preferences: m.profile_preferences(),
    library: m.settings_manage_library(),
    configuration: m.settings_configuration(),
    users: m.page_users(),
    services: m.settings_services()
  });
  const icons = {
    preferences: 'user',
    library: 'server',
    configuration: 'sliders',
    users: 'users',
    services: 'sparkles'
  } as const;

  function select(value: string) {
    const next = tabs.find((item) => item === value);
    if (!next || next === tab) return;
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- settingsHref resolves the section
    void goto(settingsHref(next), { replace: true, reset: false });
  }

  // A deep link to the last tab can otherwise open outside the phone viewport.
  let bar = $state<HTMLDivElement | null>(null);
  $effect(() => {
    const list = bar;
    const active = list?.querySelector<HTMLElement>('[data-tab="' + tab + '"]');
    if (!list || !active) return;
    // The font and the user count can both arrive after the initial layout.
    const observer = new ResizeObserver(() => {
      if (
        active.offsetLeft < list.scrollLeft ||
        active.offsetLeft + active.offsetWidth > list.scrollLeft + list.clientWidth
      )
        list.scrollLeft = active.offsetLeft;
    });
    observer.observe(list);
    for (const trigger of list.querySelectorAll('[data-tab]')) observer.observe(trigger);
    return () => observer.disconnect();
  });
</script>

<Tabs.Root value={tab} onValueChange={select}>
  <Tabs.List bind:ref={bar} class="settings-tabs" aria-label={m.settings_sections()}>
    {#each tabs as item (item)}
      <Tabs.Trigger value={item} data-tab={item}>
        <Icon name={icons[item]} size={18} />{labels[item]}
        {#if item === 'library' && issues.data?.open}
          <span class="count problems" aria-hidden="true">{issues.data.open}</span>
          <span class="visually-hidden">{countLabel(issues.data.open)}</span>
        {:else if item === 'users' && count !== undefined}
          <span class="count">{count}</span>
        {:else if item === 'services' && warning}
          <span class="warning"><span class="visually-hidden">{m.settings_attention()}</span></span>
        {/if}
      </Tabs.Trigger>
    {/each}
  </Tabs.List>
  {#each tabs as item (item)}
    <Tabs.Content value={item}>
      {#if item === tab}{@render children()}{/if}
    </Tabs.Content>
  {/each}
</Tabs.Root>

<style>
  :global(.settings-tabs) {
    position: relative;
    display: flex;
    gap: 4px;
    overflow-x: auto;
    border-bottom: 1px solid var(--white-12);
    margin-bottom: 28px;
  }
  :global(.settings-tabs [role='tab']) {
    position: relative;
    display: inline-flex;
    align-items: center;
    flex: none;
    gap: 10px;
    height: 52px;
    padding: 0 18px;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-size: var(--font-size-lg);
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
    outline-offset: -3px;
  }
  :global(.settings-tabs [role='tab']:is(:hover, [aria-selected='true'])) {
    color: var(--text-strong);
  }
  :global(.settings-tabs [aria-selected='true'] svg) {
    color: var(--accent);
  }
  :global(.settings-tabs [aria-selected='true']::after) {
    content: '';
    position: absolute;
    inset: auto 12px 0;
    height: 3px;
    border-radius: 3px 3px 0 0;
    background: var(--accent);
  }
  .count {
    box-sizing: border-box;
    display: grid;
    place-items: center;
    min-width: 22px;
    height: 22px;
    padding: 0 6px;
    background: var(--white-08);
    color: var(--text-3);
    font-size: var(--font-size-sm);
    border-radius: var(--radius-full);
  }
  .problems {
    color: var(--danger-text);
    background: var(--danger-bg);
  }
  .warning {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #ff8a65;
  }
</style>
