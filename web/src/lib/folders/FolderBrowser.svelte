<script lang="ts">
  import { ApiError } from '../api';
  import Cover from '../components/Cover.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import Icon from '../components/Icon.svelte';
  import { searchable } from '../deezer/deezer';
  import DeezerSearch from '../deezer/DeezerSearch.svelte';
  import { formatBytes, formatDuration } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import type { folderRoute } from '../settings/tabs';
  import PageState from '../shell/PageState.svelte';
  import { meQuery, serverQuery } from '../shell/session';
  import BookFolder from './BookFolder.svelte';
  import FolderActions from './FolderActions.svelte';
  import FolderTable from './FolderTable.svelte';
  import { crumbsOf, hasAudio, totals, type Root } from './folders';
  import Metadata from './Metadata.svelte';
  import { folderQuery } from './query';

  let { roots, current }: { roots: Root[]; current: ReturnType<typeof folderRoute> } = $props();
  const root = $derived(roots.find((r) => r.id === current.root));
  const names = $derived(current.names);
  const path = $derived(names.join('/'));
  const name = $derived(names.at(-1) ?? root?.name ?? m.nav_folders());
  const crumbs = $derived(crumbsOf(root, names));
  const me = meQuery();
  const server = serverQuery();
  const listing = folderQuery(
    () => root?.id ?? null,
    () => path
  );
  const missing = $derived(
    (current.root && !root) ||
      (listing.error instanceof ApiError && [400, 404].includes(listing.error.status))
  );
  const music = $derived(listing.data?.music);
  const books = $derived(listing.data?.books);
  const sums = $derived(music && totals(music.entries));
  const summary = $derived(
    sums?.tracks
      ? [
          m.folders_audio_files({ count: sums.tracks }),
          formatDuration(sums.seconds),
          formatBytes(sums.size)
        ].join(' · ')
      : ''
  );

  let selected = $derived.by(() => {
    void current;
    return undefined as string | undefined;
  });
  const entry = $derived(music?.entries.find((e) => e.name === selected));
</script>

<div class="main">
  <nav aria-label={m.folders_breadcrumb()} data-sveltekit-reset="false">
    {#if current.root}
      <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- folderHref resolves each crumb -->
      <a class="up" href={crumbs.at(-2)?.href ?? crumbs[0].href} aria-label={m.folders_up()}>
        <Icon name="chevron-up" size={16} />
      </a>
    {/if}
    <ol>
      {#each crumbs as crumb, i (i)}
        <li>
          {#if i}<Icon name="chevron-right" size={14} />{/if}
          <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- folderHref resolves each crumb -->
          <a href={crumb.href} aria-current={i === crumbs.length - 1 ? 'page' : undefined}>
            {crumb.name}
          </a>
        </li>
      {/each}
    </ol>
  </nav>

  <header>
    <div class="art">
      {#if music?.album}
        <Cover src={`/api/images/album/${music.album.id}?size=128`} seed={music.album.title} />
      {:else}
        <Icon name="folder" size={40} />
      {/if}
    </div>
    <div class="title">
      <h3 id="folder-title" tabindex="-1">{name}</h3>
      {#if root}<p class="mono">{[root.path.replace(/\/$/, ''), ...names].join('/') || '/'}</p>{/if}
      {#if summary}<p class="sum">{summary}</p>{/if}
    </div>
  </header>

  {#if !current.root}
    <FolderTable
      entries={roots.map((root) => ({
        name: root.name,
        kind: 'folder' as const,
        size: 0,
        duration_ms: 0,
        root: root.id
      }))}
      names={[]}
    />
  {:else if missing}
    <EmptyState
      icon="folder"
      title={m.folders_missing_title()}
      description={m.folders_missing_description()}
    />
  {:else}
    <PageState
      loading={listing.isPending}
      error={listing.isError}
      onretry={() => listing.refetch()}
      empty={(music ?? books)?.entries.length === 0}
      emptyIcon="folder"
      emptyTitle={m.folders_empty()}
    >
      {#if books}
        <BookFolder {names} entries={books.entries} />
      {:else if music}
        <FolderActions
          {path}
          {name}
          playable={hasAudio(music)}
          albumId={music.album?.id}
          canScan={!!me.data?.permissions.includes('start_scan')}
        />
        <Metadata {entry}>
          {#snippet action()}
            {#if music?.album && searchable(me.data, server.data?.features)}
              <DeezerSearch albumId={music.album.id} />
            {/if}
          {/snippet}
        </Metadata>
        <FolderTable
          entries={music.entries}
          {names}
          {selected}
          onselect={(name) => (selected = name)}
        />
      {/if}
    </PageState>
  {/if}
</div>

<style>
  .main {
    flex: 1;
    min-width: 0;
    padding: 22px 26px;
    display: flex;
    flex-direction: column;
    gap: 20px;
    container-type: inline-size;
  }
  nav,
  ol,
  li,
  header {
    display: flex;
    align-items: center;
  }
  nav {
    gap: 10px;
  }
  .up {
    box-sizing: border-box;
    display: grid;
    place-items: center;
    flex: none;
    width: 36px;
    height: 36px;
    border: 1px solid var(--white-14);
    border-radius: 50%;
    color: var(--text-2);
  }
  ol {
    min-width: 0;
    flex-wrap: wrap;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--font-size-md);
  }
  li {
    max-width: 100%;
    gap: 2px;
    color: var(--text-subtle);
  }
  ol a {
    padding: 6px 8px;
    overflow-wrap: anywhere;
    color: var(--text-muted);
    font-weight: 500;
    text-decoration: none;
  }
  ol a:hover,
  ol a[aria-current] {
    color: var(--text-strong);
  }
  ol a[aria-current] {
    font-weight: 600;
  }
  header {
    scroll-margin-top: calc(var(--covered) + var(--space-2));
    gap: 20px;
  }
  .art {
    display: grid;
    place-items: center;
    flex: none;
    width: 88px;
    height: 88px;
    border-radius: var(--radius-xl);
    background: var(--surface-elevated);
    color: var(--accent);
  }
  .title {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  h3 {
    margin: 0;
    line-height: 1.1;
    font-size: var(--font-size-h3);
  }
  p {
    margin: 6px 0 0;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
  .sum {
    font-size: var(--font-size-md);
    color: var(--text-3);
  }
  @container (max-width:420px) {
    header {
      flex-wrap: wrap;
      gap: 12px;
    }
  }
  @media (max-width: 600px) {
    .main {
      padding: 16px 10px;
    }
  }
</style>
