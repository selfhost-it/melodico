<script lang="ts">
  import { Tabs } from 'bits-ui';
  import type { Snippet } from 'svelte';

  /** Tabs in the segmented style of the design: arrows move between tabs, Tab goes to the panel. */
  let {
    tabs,
    value = $bindable(tabs[0]?.value),
    label,
    panel
  }: {
    tabs: { value: string; label: string }[];
    value?: string;
    /** The accessible name of the tab list. */
    label: string;
    /** The content of the panel of a tab. */
    panel: Snippet<[string]>;
  } = $props();
</script>

<Tabs.Root bind:value>
  <Tabs.List class="tabs-list" aria-label={label}>
    {#each tabs as t (t.value)}
      <Tabs.Trigger value={t.value} class="tabs-trigger">{t.label}</Tabs.Trigger>
    {/each}
  </Tabs.List>
  {#each tabs as t (t.value)}
    <Tabs.Content value={t.value} class="tabs-panel">{@render panel(t.value)}</Tabs.Content>
  {/each}
</Tabs.Root>
