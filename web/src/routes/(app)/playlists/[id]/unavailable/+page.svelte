<script lang="ts">
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { m } from '../../../../../lib/paraglide/messages';
  import {
    missingPageSize,
    playlistsQuery,
    unavailableQuery
  } from '../../../../../lib/playlists/queries';
  import Page from '../../../../../lib/shell/Page.svelte';
  import PageState from '../../../../../lib/shell/PageState.svelte';
  import { meQuery } from '../../../../../lib/shell/session';

  const id = $derived(Number(page.params.id));
  const index = $derived(Number(page.url.searchParams.get('page')));
  const start = $derived(
    Number.isInteger(index) && index > 1 && index <= 200 ? (index - 1) * missingPageSize : 0
  );
  const me = meQuery();
  const playlists = playlistsQuery();
  const current = $derived(
    playlists.data?.find((p) => p.mine && p.kind === 'manual' && p.id === id)
  );
  const entries = unavailableQuery(
    () => id,
    () => start,
    () => !!current
  );
  const denied = $derived(!current || entries.data === null);
  const playlist = $derived(resolve('/(app)/playlists/[id]', { id: String(id) }));
  const report = $derived(resolve('/(app)/playlists/[id]/unavailable', { id: String(id) }));
</script>

<Page title={m.playlist_missing_heading()}>
  {#if me.fetchStatus === 'idle'}
    {#if current && !denied}
      <a class="source" href={playlist}>
        {current.name}
      </a>
    {/if}
    <PageState
      loading={playlists.isPending || (!!current && entries.isPending)}
      error={playlists.isError || (!!current && entries.isError)}
      onretry={() => (playlists.isError ? playlists.refetch() : entries.refetch())}
      empty={denied || !entries.data?.length}
      emptyIcon="list"
      emptyTitle={denied ? m.error_not_found() : m.playlist_missing_empty()}
    >
      <ul>
        {#each entries.data ?? [] as entry (entry.entry_id)}
          {@const title = m.playlist_missing_go({ position: entry.position + 1 })}
          <li>
            <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- playlist is resolved before adding the fragment -->
            <a href={`${playlist}#entry-${entry.entry_id}`} {title}>
              <span class="number">{entry.position + 1}</span>
              <span>
                <strong>{entry.unavailable?.title ?? m.playlist_missing_unknown()}</strong>
                {#if entry.unavailable?.artist}<span class="artist">
                    {entry.unavailable.artist}
                  </span>{/if}
              </span>
              <span class="status">
                {entry.unavailable?.removed
                  ? m.playlist_missing_removed()
                  : m.playlist_missing_temporary()}
              </span>
            </a>
          </li>
        {/each}
      </ul>
    </PageState>
    {#if !denied && (start > 0 || (current?.unavailable_count ?? 0) > missingPageSize)}
      <nav aria-label={m.playlist_missing_heading()}>
        {#if start > 0}
          <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- report is resolved before adding the page -->
          <a href={`${report}?page=${index - 1}`}>
            {m.playlist_missing_prev()}
          </a>
        {/if}
        {#if start + missingPageSize < (current?.unavailable_count ?? 0)}
          <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- report is resolved before adding the page -->
          <a href={`${report}?page=${start / missingPageSize + 2}`}>
            {m.playlist_missing_next()}
          </a>
        {/if}
      </nav>
    {/if}
  {/if}
</Page>

<style>
  .source,
  nav a {
    display: inline-block;
    color: var(--accent);
    padding: var(--space-3) 0;
    overflow-wrap: anywhere;
  }
  ul {
    list-style: none;
    padding: 0;
  }
  li a {
    display: grid;
    grid-template-columns: 3rem minmax(0, 1fr) minmax(10rem, 35%);
    align-items: center;
    padding: var(--space-3) var(--space-2);
    border-bottom: 1px solid var(--white-08);
    gap: var(--space-2);
    overflow-wrap: anywhere;
    color: var(--text);
  }
  .artist,
  .status,
  .number {
    display: block;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  .number {
    font-variant-numeric: tabular-nums;
  }
  li a:hover,
  li a:focus-visible {
    background: var(--white-05);
  }
  nav {
    display: flex;
    justify-content: space-between;
    gap: var(--space-3);
  }
  @media (max-width: 640px) {
    li a {
      grid-template-columns: 3rem minmax(0, 1fr);
    }
    .status {
      grid-column: 2;
    }
  }
</style>
