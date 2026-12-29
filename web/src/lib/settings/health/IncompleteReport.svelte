<script lang="ts">
  import { resolve } from '$app/paths';
  import { tick } from 'svelte';
  import { api, ApiError, queryClient } from '../../api';
  import type { components } from '../../api/schema';
  import { refreshHealth } from '../../api/track-refresh';
  import Button from '../../components/Button.svelte';
  import EmptyState from '../../components/EmptyState.svelte';
  import Icon from '../../components/Icon.svelte';
  import { toast } from '../../components/toast.svelte';
  import { folderHref, namesOf } from '../../folders/folders';
  import { m } from '../../paraglide/messages';
  import ReportPages from './ReportPages.svelte';
  import { incompletePage } from './reports';

  let pending = $state<number>();
  let start = $state<HTMLDivElement>();

  function describe({ disc, first, last }: components['schemas']['AlbumGap']) {
    if (disc == null)
      return first === last ? m.album_disc({ number: first }) : m.health_gap_discs({ first, last });
    return first === last
      ? m.health_gap_one({ disc, track: first })
      : m.health_gap_tracks({ disc, first, last });
  }

  async function accept({ id, signature }: components['schemas']['IncompleteAlbum']) {
    if (pending !== undefined) return;
    pending = id;
    try {
      await api.POST('/api/admin/library/health/incomplete/{id}/accept', {
        params: { path: { id } },
        body: { signature }
      });
      toast(m.health_gap_hidden());
    } catch (error) {
      if (error instanceof ApiError && error.status === 409) toast(m.health_gap_changed());
      else {
        if (!(error instanceof ApiError && [401, 403].includes(error.status)))
          toast(m.action_failed());
        pending = undefined;
        return;
      }
    }
    await refreshHealth(queryClient);
    pending = undefined;
    await tick();
    start?.focus();
  }
</script>

<div tabindex="-1" bind:this={start}>
  <ReportPages
    report="incomplete"
    load={incompletePage}
    totalLabel={(count) => m.albums_count({ count })}
  >
    {#snippet children(data)}
      <p>{m.health_gap_reason()}</p>
      <p>{m.health_gap_hide()}</p>
      {#if !data.items.length}
        <EmptyState icon="album" title={m.health_gap_empty()} />
      {:else}
        <ul role="list" aria-label={m.health_incomplete()}>
          {#each data.items as album (album.id)}
            <li>
              <div>
                <a class="album" href={resolve('/(app)/albums/[id]', { id: String(album.id) })}>
                  <bdi>{album.title}</bdi>
                </a>
                {#if album.path != null}
                  <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- folderHref resolves the album folder -->
                  <a href={folderHref('music', namesOf(album.path))}>
                    <Icon name="folder" size={16} /><bdi>{album.path || m.health_read_root()}</bdi>
                  </a>
                {/if}
              </div>
              <div>
                {#each album.gaps as gap (describe(gap))}
                  <div>{describe(gap)}</div>
                {/each}
              </div>
              <Button
                label={m.health_gap_accept() + ' · ' + album.title}
                disabled={pending !== undefined}
                onclick={() => accept(album)}
              >
                {m.health_gap_accept()}
              </Button>
            </li>
          {/each}
        </ul>
      {/if}
    {/snippet}
  </ReportPages>
</div>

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
    margin: var(--space-5) 0 0;
  }
  li {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(230px, 100%), 1fr));
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) 0;
    border-top: 1px solid var(--white-12);
  }
  a {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    width: fit-content;
    min-height: var(--control-height);
    color: var(--text-2);
  }
  .album {
    font-weight: 600;
    color: var(--text-strong);
  }
  a :global(svg) {
    flex: none;
  }
  li :global(button) {
    justify-self: start;
  }
</style>
