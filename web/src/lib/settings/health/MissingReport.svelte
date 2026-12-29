<script lang="ts">
  import EmptyState from '../../components/EmptyState.svelte';
  import { m } from '../../paraglide/messages';
  import { getLocale } from '../../paraglide/runtime';
  import { fromSeconds } from '../settings';
  import ReportPages from './ReportPages.svelte';
  import { missingTracks } from './reports';

  const dates = $derived(
    new Intl.DateTimeFormat(getLocale(), {
      dateStyle: 'medium',
      timeStyle: 'medium'
    })
  );
</script>

{#snippet moment(seconds: number)}
  {@const date = fromSeconds(seconds)}
  {#if Number.isFinite(date.getTime())}
    <time datetime={date.toISOString()}>{dates.format(date)}</time>
  {:else}
    {m.health_date_unknown()}
  {/if}
{/snippet}

<ReportPages
  report="missing"
  load={missingTracks}
  totalLabel={(count) => m.tracks_count({ count })}
>
  {#snippet children(data)}
    <p>
      <strong>
        {data.missing_days === 0
          ? m.removal_immediate()
          : m.health_retention({ count: data.missing_days })}
      </strong>
      {m.health_cleanup()}
    </p>
    <p>{m.health_return()}</p>
    {#if !data.items.length}
      <EmptyState icon="track" title={m.health_empty()} />
    {:else}
      <ul role="list" aria-label={m.health_missing_tracks()}>
        {#each data.items as item (item.id)}
          <li>
            <bdi>{item.path ?? m.health_unknown_path({ id: item.id })}</bdi>
            <dl>
              <div>
                <dt>{m.health_since()}</dt>
                <dd>{@render moment(item.missing_since)}</dd>
              </div>
              <div>
                <dt>{m.health_eligible()}</dt>
                <dd>{@render moment(item.eligible_at)}</dd>
              </div>
            </dl>
          </li>
        {/each}
      </ul>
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
    margin: var(--space-5) 0 0;
    padding: 0;
    list-style: none;
  }
  li,
  dl {
    display: grid;
    gap: var(--space-3);
    align-items: center;
  }
  li {
    padding: var(--space-4) 0;
    border-top: 1px solid var(--white-12);
  }
  bdi {
    overflow-wrap: anywhere;
    white-space: break-spaces;
    font-weight: 600;
  }
  dl {
    grid-template-columns: repeat(auto-fit, minmax(min(13rem, 100%), 1fr));
    margin: 0;
    font-size: var(--font-size-md);
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    margin: var(--space-1) 0 0;
  }
  @media (min-width: 1080px) {
    li {
      grid-template-columns: minmax(0, 1fr) minmax(27rem, 1.2fr);
    }
  }
</style>
