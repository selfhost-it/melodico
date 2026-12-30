<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { api, body, keys } from '../../api';
  import Icon from '../../components/Icon.svelte';
  import { formatNumber } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import Section from '../../profile/Section.svelte';
  import PageState from '../../shell/PageState.svelte';
  import type { AccessChecks } from '../storage/access.svelte';
  import MissingLyrics from './MissingLyrics.svelte';
  import ScanActions from './ScanActions.svelte';
  import { reportHref } from './reports';

  let { access }: { access?: AccessChecks } = $props();
  const summary = createQuery(() => ({
    queryKey: [...keys.health, 'summary'],
    queryFn: async ({ signal }) => body(await api.GET('/api/admin/library/health', { signal })),
    gcTime: 0
  }));
</script>

<div class="summary">
  <Section title={m.health_title()} icon="activity">
    {#snippet tools()}<ScanActions />{/snippet}
    <PageState
      loading={summary.isPending}
      error={summary.isError}
      onretry={() => summary.refetch()}
    >
      {#if summary.data}
        <div class="reports">
          <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- reportHref resolves the section -->
          <a href={reportHref('missing')}>
            <Icon name="track" size={18} />
            <span>{m.health_missing_tracks()}</span>
            <strong class="num">{formatNumber(summary.data.missing)}</strong>
            <Icon name="chevron-right" size={18} />
          </a>
          <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- reportHref resolves the section -->
          <a href={reportHref('unreadable')}>
            <Icon name="alert" size={18} />
            <span>{m.health_read_details()}</span>
            <strong class="num">{formatNumber(summary.data.unreadable ?? 0)}</strong>
            <Icon name="chevron-right" size={18} />
          </a>
          <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- reportHref resolves the section -->
          <a href={reportHref('copies')}>
            <Icon name="copy" size={18} />
            <span>{m.health_copies()}</span>
            <strong class="num">{formatNumber(summary.data.copies ?? 0)}</strong>
            <Icon name="chevron-right" size={18} />
          </a>
          <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- reportHref resolves the section -->
          <a href={reportHref('incomplete')}>
            <Icon name="album" size={18} />
            <span>{m.health_incomplete()}</span>
            <strong class="num">{formatNumber(summary.data.incomplete ?? 0)}</strong>
            <Icon name="chevron-right" size={18} />
          </a>
        </div>
      {/if}
    </PageState>
    {#if access}<MissingLyrics {access} />{/if}
  </Section>
</div>

<style>
  .summary {
    grid-column: 1 / -1;
    min-width: 0;
  }
  .reports {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(240px, 100%), 1fr));
    gap: var(--space-3);
  }
  a {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3);
    border-radius: var(--radius-lg);
    color: var(--text);
    background: var(--white-06);
    text-decoration: none;
  }
  a:hover {
    background: var(--white-12);
  }
  span {
    flex: 1;
    overflow-wrap: anywhere;
  }
  strong {
    color: var(--text-strong);
    font-size: var(--font-size-lg);
  }
</style>
