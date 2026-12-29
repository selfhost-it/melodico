<script lang="ts">
  import { resolve } from '$app/paths';
  import EmptyState from '../../components/EmptyState.svelte';
  import Icon from '../../components/Icon.svelte';
  import { folderHref, namesOf } from '../../folders/folders';
  import { formatNumber, formatClock } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import ReportPages from './ReportPages.svelte';
  import { copiesPage, copyFiles, filePageSize } from './reports';

  let opened = $state<number>();
  const fileLabel = (files: number) => m.health_copy_files({ files: formatNumber(files) });
</script>

<ReportPages
  report="copies"
  load={copiesPage}
  totalLabel={(groups, data) =>
    m.health_copy_total({ groups: formatNumber(groups), files: formatNumber(data.files) })}
>
  {#snippet children(data)}
    <p>{m.health_copy_reason()}</p>
    <p>{m.health_copy_limits()}</p>
    {#if !data.items.length}
      <EmptyState icon="copy" title={m.health_copy_empty()} />
    {:else}
      <ul role="list" aria-label={m.health_copies()}>
        {#each data.items as group (group.id)}
          {@const expanded = opened === group.id}
          <li>
            <button
              type="button"
              aria-expanded={expanded}
              onclick={() => (opened = expanded ? undefined : group.id)}
            >
              <strong><bdi>{group.title}</bdi></strong>
              <span>{fileLabel(group.files)}</span>
              <Icon name={expanded ? 'chevron-up' : 'chevron-down'} size={18} />
            </button>
            {#if expanded}
              <div class="detail">
                <ReportPages
                  report="copies"
                  group={group.id}
                  limit={filePageSize}
                  load={(cursor, signal) => copyFiles(group.id, cursor, signal)}
                  totalLabel={() => m.health_copy_paths()}
                >
                  {#snippet children(details)}
                    <ul role="list" aria-label={m.health_copy_paths()}>
                      {#each details.items as track (track.id)}
                        <li class="file">
                          <div>
                            <strong><bdi>{track.title}</bdi></strong>
                            <a href={resolve('/(app)/albums/[id]', { id: String(track.album_id) })}>
                              <bdi>{track.album}</bdi>
                            </a>
                          </div>
                          <div>
                            {#if track.path}
                              <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- folderHref resolves the containing folder -->
                              <a href={folderHref('music', namesOf(track.path).slice(0, -1))}>
                                <Icon name="folder" size={16} /><bdi>{track.path}</bdi>
                              </a>
                            {:else}
                              {m.health_unknown_path({ id: track.id })}
                            {/if}
                            <span class="num">
                              {formatClock(track.duration_ms / 1000)} · {track.container.toUpperCase()}{track.container !==
                              track.codec
                                ? ' / ' + track.codec.toUpperCase()
                                : ''}
                            </span>
                          </div>
                        </li>
                      {/each}
                    </ul>
                  {/snippet}
                </ReportPages>
              </div>
            {/if}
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
  ul {
    padding: 0;
    list-style: none;
    margin: var(--space-3) 0 0;
  }
  li {
    border-top: 1px solid var(--white-12);
  }
  button,
  a {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-height: var(--control-height);
    color: var(--text-strong);
  }
  button {
    padding: var(--space-3);
    width: 100%;
    text-align: left;
    background: transparent;
    border: none;
    border-radius: var(--radius-lg);
    font: inherit;
    cursor: pointer;
    overflow-wrap: anywhere;
  }
  button:hover,
  button[aria-expanded='true'] {
    background: var(--white-06);
  }
  strong {
    flex: 1;
    min-width: 0;
  }
  span {
    color: var(--text-2);
  }
  .detail {
    padding: var(--space-3);
  }
  .file {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(260px, 100%), 1fr));
    gap: var(--space-2);
    padding: var(--space-3) 0;
  }
  a {
    width: fit-content;
  }
  a :global(svg) {
    flex: none;
  }
</style>
