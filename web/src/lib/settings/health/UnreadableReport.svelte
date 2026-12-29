<script lang="ts">
  import EmptyState from '../../components/EmptyState.svelte';
  import { folderHref, namesOf } from '../../folders/folders';
  import { formatNumber, formatDayTime } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import { fromSeconds } from '../settings';
  import ReportPages from './ReportPages.svelte';
  import { unreadablePage } from './reports';

  const phase = {
    walk: m.health_read_walk,
    tags: m.health_read_tags,
    fingerprint: m.health_read_fingerprint
  };
  const advice = {
    name: m.health_read_name,
    permission: m.health_read_permission,
    read: m.health_read_io,
    format: m.health_read_format,
    unknown: m.health_read_unknown
  };
</script>

<ReportPages
  report="unreadable"
  load={unreadablePage}
  totalLabel={(total) => m.health_read_total({ total: formatNumber(total) })}
>
  {#snippet children(data)}
    {@const latest = data.latest}
    {#if latest}
      <p>
        <strong>
          {m.health_read_since({ when: formatDayTime(fromSeconds(latest.checked_at)) })}
        </strong>
      </p>
      {#if latest.folders}
        <p>
          {m.health_read_partial({
            count: formatNumber(latest.found),
            folders: formatNumber(latest.folder_count)
          })}
        </p>
        <p>
          <bdi>
            {latest.folders.join(' · ')}{latest.folder_count > latest.folders.length ? ' …' : ''}
          </bdi>
        </p>
      {:else}
        <p>{m.health_read_full({ count: formatNumber(latest.found) })}</p>
      {/if}
      {#if latest.truncated}
        <p><strong>{m.health_read_limit({ limit: formatNumber(data.max_details) })}</strong></p>
      {/if}
      <p>{m.health_read_check()}</p>
      {#if !data.items.length}
        {#if !latest.truncated}
          <EmptyState icon="folder" title={m.health_read_empty()} />
        {/if}
      {:else}
        <ul role="list" aria-label={m.health_read_details()}>
          {#each data.items as item (item.id)}
            <li>
              <div>
                <strong>
                  <bdi>
                    {item.path ??
                      (item.category === 'name'
                        ? m.health_read_root()
                        : m.health_read_path_missing())}
                  </bdi>
                </strong>
                <p>{phase[item.phase]()} · {formatDayTime(fromSeconds(item.observed_at))}</p>
              </div>
              <div>
                {advice[item.category]()}
                {#if item.path && item.phase !== 'walk'}
                  <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- folderHref resolves the containing folder -->
                  <a href={folderHref('music', namesOf(item.path).slice(0, -1))}>
                    {m.health_read_parent()}
                  </a>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    {:else}
      <EmptyState icon="folder" title={m.health_read_pending()} />
    {/if}
  {/snippet}
</ReportPages>

<style>
  p {
    color: var(--text-2);
    margin: var(--space-2) 0;
    max-width: 76ch;
    line-height: 1.5;
  }
  strong {
    color: var(--text);
  }
  ul {
    padding: 0;
    list-style: none;
    margin: var(--space-5) 0 0;
  }
  li {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(280px, 100%), 1fr));
    gap: var(--space-2);
    padding: var(--space-3) 0;
    border-top: 1px solid var(--white-12);
  }
  a {
    display: flex;
    align-items: center;
    width: fit-content;
    min-height: var(--control-height);
    color: var(--text-strong);
  }
</style>
