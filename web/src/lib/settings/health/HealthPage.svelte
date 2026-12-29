<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import Icon from '../../components/Icon.svelte';
  import Tabs from '../../components/Tabs.svelte';
  import { m } from '../../paraglide/messages';
  import Section from '../../profile/Section.svelte';
  import { settingsHref } from '../tabs';
  import HealthStatus from './HealthStatus.svelte';
  import UnreadableReport from './UnreadableReport.svelte';
  import CopyReport from './CopyReport.svelte';
  import IncompleteReport from './IncompleteReport.svelte';
  import MissingReport from './MissingReport.svelte';
  import { reportHref, reports } from './reports';

  const selected = $derived(
    reports.find((report) => report === page.url.searchParams.get('report')) ?? reports[0]
  );
  const tabs = $derived([
    { value: 'missing', label: m.health_missing() },
    { value: 'unreadable', label: m.health_unreadable() },
    { value: 'copies', label: m.health_copies() },
    { value: 'incomplete', label: m.health_incomplete() }
  ]);

  function select(value: string) {
    const report = reports.find((item) => item === value);
    if (!report || report === selected) return;
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- reportHref resolves the section
    void goto(reportHref(report), { replace: true, reset: false });
  }
</script>

<div class="health">
  <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- settingsHref resolves the section -->
  <a href={settingsHref('library')}>
    <Icon name="chevron-left" size={18} />{m.settings_manage_library()}
  </a>
  <Section title={m.health_title()}>
    <HealthStatus />
    <Tabs {tabs} label={m.health_title()} bind:value={() => selected, select}>
      {#snippet panel(report)}
        {#if report === 'missing'}
          <MissingReport />
        {:else if report === 'unreadable'}
          <UnreadableReport />
        {:else if report === 'copies'}
          <CopyReport />
        {:else if report === 'incomplete'}
          <IncompleteReport />
        {/if}
      {/snippet}
    </Tabs>
  </Section>
</div>

<style>
  .health {
    max-width: 1180px;
    overflow-wrap: anywhere;
  }
  a {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    min-height: var(--control-height);
    margin-bottom: var(--space-2);
    font-weight: 600;
    color: var(--text-2);
    text-decoration: none;
  }
  a:hover {
    color: var(--text-strong);
  }
  .health :global(.tabs-list) {
    flex-wrap: wrap;
    border-radius: var(--radius-3xl);
  }
</style>
