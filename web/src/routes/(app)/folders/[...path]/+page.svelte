<script lang="ts">
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { ApiError } from '../../../../lib/api';
  import { searchable } from '../../../../lib/deezer/deezer';
  import DeezerSearch from '../../../../lib/deezer/DeezerSearch.svelte';
  import EmptyState from '../../../../lib/components/EmptyState.svelte';
  import Icon from '../../../../lib/components/Icon.svelte';
  import BookFolder from '../../../../lib/folders/BookFolder.svelte';
  import FolderActions from '../../../../lib/folders/FolderActions.svelte';
  import FolderTable from '../../../../lib/folders/FolderTable.svelte';
  import FolderTree from '../../../../lib/folders/FolderTree.svelte';
  import { crumbsOf, hasAudio, namesOf, routePath, totals } from '../../../../lib/folders/folders';
  import Metadata from '../../../../lib/folders/Metadata.svelte';
  import { folderQuery } from '../../../../lib/folders/query';
  import Totals from '../../../../lib/folders/Totals.svelte';
  import { formatBytes, formatDuration } from '../../../../lib/i18n/format';
  import { m } from '../../../../lib/paraglide/messages';
  import Page from '../../../../lib/shell/Page.svelte';
  import PageState from '../../../../lib/shell/PageState.svelte';
  import { meQuery, serverQuery } from '../../../../lib/shell/session';

  /**
   * "Cartelle": the music folder as the disk has it. The server keeps every
   * request inside the music folder (docs/library-api.md, "Folders").
   */
  const path = $derived(page.params.path ?? '');
  const me = meQuery();
  const server = serverQuery();
  const names = $derived(namesOf(path));
  const music = $derived(me.data?.libraries.includes('music'));
  const books = $derived(me.data?.libraries.includes('audiobooks'));
  const configured = $derived(server.data?.features?.audiobooks);
  const selectedRoot = $derived(page.url.searchParams.get('library'));
  const bookRoot = $derived(selectedRoot === 'audiobooks' || (!selectedRoot && !music && books));
  const folder = folderQuery(
    () => path,
    () => !!music && !bookRoot
  );
  // A folder that is not there, or out of the music folder.
  const missing = $derived(
    folder.error instanceof ApiError && [400, 404].includes(folder.error.status)
  );
  const crumbs = $derived(crumbsOf(names));
  const folderHref = (names: string[]) =>
    resolve('/(app)/folders/[...path]', { path: routePath(names) });
  const name = $derived(names.at(-1) ?? m.folders_root());
  const playable = $derived(folder.data ? hasAudio(folder.data) : false);
  const sums = $derived(folder.data && totals(folder.data.entries));
  // "11 file audio · 50 min · 1,3 GB" under the path.
  const summary = $derived(
    sums?.tracks
      ? [
          m.folders_audio_files({ count: sums.tracks }),
          formatDuration(sums.seconds),
          formatBytes(sums.size)
        ].join(' · ')
      : ''
  );

  // The audio file whose tags show, in this folder only.
  let chosen: { path: string; name: string } | undefined = $state();
  const selected = $derived(chosen?.path === path ? chosen.name : undefined);
  const entry = $derived(folder.data?.entries.find((e) => e.name === selected));
</script>

<Page title={m.nav_folders()}>
  {#if music && books && configured}
    <nav class="libraries" aria-label={m.nav_library()}>
      <a aria-current={!bookRoot ? 'page' : undefined} href={folderHref([])}>{m.lib_music()}</a>
      <a
        aria-current={bookRoot ? 'page' : undefined}
        href={resolve('/(app)/folders/[...path]?library=audiobooks', { path: '' })}
      >
        {m.nav_audiobooks()}
      </a>
    </nav>
  {/if}
  {#if bookRoot && books && configured === false}
    <EmptyState icon="folder" title={m.folders_missing_title()} />
  {:else if bookRoot && books}
    {#if configured}<BookFolder {path} />{/if}
  {:else if bookRoot || !music}<p>{m.api_forbidden_library()}</p>
  {:else}
    <Totals />
    <div class="panel">
      <FolderTree current={names} />
      <div class="main">
        <nav class="crumbs" aria-label={m.folders_breadcrumb()}>
          {#if names.length}
            <a class="up" href={folderHref(names.slice(0, -1))} aria-label={m.folders_up()}>
              <Icon name="chevron-up" size={16} />
            </a>
          {/if}
          <ol>
            {#each crumbs as crumb, i (i)}
              <li>
                {#if i}<span class="sep" aria-hidden="true">
                    <Icon name="chevron-right" size={14} />
                  </span>{/if}
                <a
                  href={folderHref(crumb.names)}
                  aria-current={i === crumbs.length - 1 ? 'page' : undefined}
                >
                  {crumb.name}
                </a>
              </li>
            {/each}
          </ol>
        </nav>

        {#if missing}
          <EmptyState
            icon="folder"
            title={m.folders_missing_title()}
            description={m.folders_missing_description()}
          />
        {:else}
          <PageState
            loading={folder.isPending}
            error={folder.isError}
            empty={folder.data?.entries.length === 0}
            emptyIcon="folder"
            emptyTitle={m.folders_empty()}
            onretry={() => folder.refetch()}
          >
            {#if folder.data}
              <div class="folder">
                <header>
                  <span class="art"><Icon name="folder" size={40} /></span>
                  <div class="title">
                    <h2>{name}</h2>
                    <p class="mono">/{path}</p>
                    {#if summary}<p class="sum">{summary}</p>{/if}
                  </div>
                  <FolderActions
                    {path}
                    {name}
                    {playable}
                    albumId={folder.data.album?.id}
                    canScan={!!me.data?.permissions.includes('start_scan')}
                  />
                </header>
                <Metadata {entry}>
                  {#snippet action()}
                    {#if folder.data?.album && searchable(me.data, server.data?.features)}
                      <DeezerSearch albumId={folder.data.album.id} />
                    {/if}
                  {/snippet}
                </Metadata>
                <FolderTable
                  entries={folder.data.entries}
                  {names}
                  {selected}
                  onselect={(name) => (chosen = { path, name })}
                />
              </div>
            {/if}
          </PageState>
        {/if}
      </div>
    </div>
  {/if}
</Page>

<style>
  .libraries {
    display: flex;
    gap: 8px;
    margin-bottom: 18px;
  }
  .libraries a {
    display: flex;
    align-items: center;
    min-height: 44px;
    border: 1px solid var(--white-18);
    border-radius: 24px;
    padding-inline: 16px;
    font-weight: 600;
  }
  .libraries a[aria-current] {
    background: var(--text);
    color: var(--bg);
  }
  /* The tree beside the folder; on a phone the folder alone. */
  .panel {
    display: flex;
    min-height: 560px;
    border: 1px solid var(--white-06);
    border-radius: var(--radius-panel);
    background: var(--surface-raised);
  }

  .main {
    flex: 1;
    min-width: 0;
    padding: var(--space-6);
  }

  @media (max-width: 900px) {
    .panel {
      display: block;
      min-height: 0;
      border: 0;
      background: none;
    }

    .main {
      padding: 0;
    }
  }

  .crumbs {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: var(--space-6);
  }

  .up {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: 36px;
    border: 1px solid var(--white-14);
    border-radius: 50%;
    color: var(--text-2);
  }

  ol {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--font-size-md);
  }

  li {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .sep {
    display: grid;
    color: var(--text-subtle);
  }

  ol a {
    padding: 6px var(--space-2);
    border-radius: var(--radius-md);
    color: var(--text-muted);
    font-weight: 500;
    text-decoration: none;
  }

  ol a:hover {
    color: var(--text);
  }

  ol a[aria-current='page'] {
    color: var(--text-strong);
    font-weight: 600;
  }

  .folder {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-5);
  }

  .art {
    display: grid;
    flex: 0 0 88px;
    width: 88px;
    place-items: center;
    height: 88px;
    border-radius: var(--radius-xl);
    background: var(--surface-elevated);
    color: var(--accent);
  }

  .title {
    display: flex;
    flex: 1 1 280px;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-stat);
    line-height: 1;
    overflow-wrap: anywhere;
  }

  .title .sum {
    color: var(--text-muted);
  }

  .title p {
    margin: 0;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }
</style>
