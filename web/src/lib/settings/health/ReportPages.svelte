<script lang="ts" generics="T extends ReportData">
  import { createQuery } from '@tanstack/svelte-query';
  import type { Snippet } from 'svelte';
  import { connection, keys, live } from '../../api';
  import Button from '../../components/Button.svelte';
  import { formatNumber } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import PageState from '../../shell/PageState.svelte';
  import { pageSize, type Report, type ReportData } from './reports';

  let {
    report,
    group,
    limit = pageSize,
    load,
    totalLabel,
    children
  }: {
    report: Report | 'issues';
    group?: number | string;
    limit?: number;
    load: (cursor: string | undefined, signal: AbortSignal) => Promise<T>;
    totalLabel: (total: number, data: T) => string;
    children: Snippet<[T]>;
  } = $props();

  // Keep only cursors between pages. A scan can change the order even at the same total.
  let history = $state<{ cursors: string[]; total: number; resyncs: number; scan?: number }>();
  const cursors = $derived(
    history?.resyncs === connection.healthResyncs && history.scan === live.ended.scan?.id
      ? history.cursors
      : []
  );
  const result = createQuery(() => {
    const cursor = cursors.at(-1);
    return {
      queryKey: [...(report === 'issues' ? keys.issues : keys.health), report, group, cursor],
      queryFn: ({ signal }) => load(cursor, signal),
      gcTime: 0
    };
  });

  // A change in another tab can also make the trailing page empty.
  $effect(() => {
    const data = result.data;
    if (
      history &&
      data &&
      ((report !== 'issues' && data.total !== history.total) || !data.items.length)
    ) {
      history = undefined;
    }
  });

  let start = $state<HTMLDivElement>();
  function move(total: number, next?: string) {
    history = {
      cursors: next ? [...cursors, next] : cursors.slice(0, -1),
      resyncs: connection.healthResyncs,
      scan: live.ended.scan?.id,
      total
    };
    start?.focus();
  }
</script>

<div tabindex="-1" bind:this={start}>
  <PageState loading={result.isPending} error={result.isError} onretry={() => result.refetch()}>
    {#if result.data}
      {@const data = result.data}
      {#if report !== 'issues' || cursors.length || data.next}
        <header>
          <h3 aria-live="polite">
            {totalLabel(data.total, data)}
            {#if cursors.length || data.next}
              <span>
                {m.health_page({
                  page: formatNumber(cursors.length + 1),
                  pages: formatNumber(Math.ceil(data.total / limit))
                })}
              </span>
            {/if}
          </h3>
          {#if cursors.length || data.next}
            <div class="paging">
              <Button
                variant="icon"
                icon="chevron-left"
                label={m.health_previous()}
                disabled={!cursors.length || result.isFetching}
                onclick={() => move(data.total)}
              />
              <Button
                variant="icon"
                icon="chevron-right"
                label={m.health_next()}
                disabled={!data.next || result.isFetching}
                onclick={() => data.next && move(data.total, data.next)}
              />
            </div>
          {/if}
        </header>
      {/if}
      {@render children(data)}
    {/if}
  </PageState>
</div>

<style>
  header,
  h3,
  .paging {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  header {
    justify-content: space-between;
    margin-bottom: var(--space-2);
  }
  h3 {
    flex-wrap: wrap;
    margin: 0;
    font-size: var(--font-size-lg);
  }
  span {
    font-size: var(--font-size-md);
    font-weight: 500;
    color: var(--text-muted);
  }
</style>
