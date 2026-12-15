<script lang="ts">
  import { resolve } from '$app/paths';
  import { can } from '../../../lib/actions/actions';
  import Chip from '../../../lib/components/Chip.svelte';
  import { coverSizes } from '../../../lib/components/cover';
  import Icon from '../../../lib/components/Icon.svelte';
  import { m } from '../../../lib/paraglide/messages';
  import { newPlaylist } from '../../../lib/playlists/edit';
  import { playlistFilters, type PlaylistFilter } from '../../../lib/playlists/meta';
  import PlaylistCard from '../../../lib/playlists/PlaylistCard.svelte';
  import { playlistsQuery } from '../../../lib/playlists/queries';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery, prefsQuery, savePrefs } from '../../../lib/shell/session';

  /**
   * The playlists: those of the user and the shared ones, the last changed first,
   * after the two cards that create one. A listener creates none, so sees no such card. The chips
   * filter them; the covers take the size of the preference `cover_size`.
   */
  const me = meQuery();
  const prefs = prefsQuery();
  const playlists = playlistsQuery();
  const contribute = $derived(can(me.data).contribute);
  let filter = $state<PlaylistFilter>('all');
  const all = $derived(playlists.data ?? []);
  const size = $derived(prefs.data?.cover_size ?? 'medium');
  const filters = $derived([
    { key: 'all', label: m.playlists_filter_all() },
    { key: 'mine', label: m.playlists_filter_mine() },
    { key: 'smart', label: m.playlists_filter_smart() },
    { key: 'shared', label: m.playlists_filter_shared() }
  ] as const);
  const sizes = $derived([
    { key: 'small', icon: 'covers-small', label: m.cover_size_small() },
    { key: 'medium', icon: 'covers-medium', label: m.cover_size_medium() },
    { key: 'large', icon: 'covers-large', label: m.cover_size_large() }
  ] as const);
</script>

<Page title={m.nav_playlists()}>
  <div class="tools">
    <p class="sort"><span>{m.playlists_sort()}</span>{m.playlists_sort_recent()}</p>
    <div class="segmented" role="group" aria-label={m.cover_size()}>
      {#each sizes as option (option.key)}
        <button
          type="button"
          aria-label={option.label}
          title={option.label}
          aria-pressed={size === option.key}
          onclick={() => void savePrefs({ cover_size: option.key })}
        >
          <Icon name={option.icon} size={17} />
        </button>
      {/each}
    </div>
  </div>
  {#if all.length}
    <div class="filters" role="group" aria-label={m.playlists_filter()}>
      {#each filters as option (option.key)}
        <Chip
          pressed={filter === option.key}
          count={all.filter(playlistFilters[option.key]).length}
          onclick={() => (filter = option.key)}
        >
          {option.label}
        </Chip>
      {/each}
    </div>
  {/if}
  <PageState
    loading={playlists.isPending}
    error={playlists.isError}
    empty={!contribute && playlists.data?.length === 0}
    emptyIcon="list"
    emptyTitle={m.playlists_empty()}
    emptyDescription={m.playlists_empty_hint()}
    onretry={() => playlists.refetch()}
  >
    <ul class="grid" style:--cover-min="{coverSizes[size]}px">
      {#if contribute && filter !== 'shared'}
        <li>
          <button type="button" class="tile manual" onclick={() => void newPlaylist()}>
            <span class="tile-icon"><Icon name="plus" size={26} /></span>
            <span class="tile-text">
              <span class="tile-title">{m.playlists_create()}</span>
              <span class="tile-hint">{m.playlists_create_hint()}</span>
            </span>
          </button>
        </li>
        <li>
          <a class="tile smart" href={resolve('/(app)/playlists/new-smart')}>
            <span class="tile-icon"><Icon name="smart" size={26} /></span>
            <span class="tile-text">
              <span class="tile-title">{m.playlists_create_smart()}</span>
              <span class="tile-hint">{m.playlists_create_smart_hint()}</span>
            </span>
          </a>
        </li>
      {/if}
      {#each all.filter(playlistFilters[filter]) as playlist (playlist.id)}
        <PlaylistCard {playlist} />
      {/each}
    </ul>
  </PageState>
</Page>

<style>
  .tools,
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
    margin: 0 0 var(--space-6);
  }

  .filters {
    gap: var(--space-2);
  }

  .segmented {
    display: flex;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-full);
  }

  .segmented button {
    display: grid;
    place-items: center;
    width: 40px;
    height: 38px;
    border: 0;
    border-radius: var(--radius-full);
    background: none;
    color: var(--text-muted);
    cursor: pointer;
  }

  .segmented button[aria-pressed='true'] {
    background: var(--white-14);
    color: var(--text);
  }

  .sort {
    display: flex;
    gap: 6px;
    margin: 0;
    padding: 10px 16px;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-full);
    font-weight: 500;
  }

  .sort span {
    color: var(--text-muted);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(var(--cover-min), 100%), 1fr));
    gap: 32px 24px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .tile {
    position: relative;
    display: block;
    box-sizing: border-box;
    width: 100%;
    aspect-ratio: 1;
    overflow: hidden;
    padding: 0;
    border: 1px solid var(--white-08);
    border-radius: var(--radius-xl);
    background: var(--surface-raised);
    color: var(--text);
    font: inherit;
    text-align: left;
    text-decoration: none;
    cursor: pointer;
    transition:
      transform var(--duration-medium) var(--ease-out),
      border-color var(--duration-medium) ease;
  }

  .tile:hover,
  .tile:focus-visible {
    transform: translateY(-3px);
    border-color: var(--white-24);
    text-decoration: none;
  }

  .manual {
    --tile: var(--accent-orange);
  }

  .smart {
    --tile: var(--accent);
  }

  .tile::before {
    content: '';
    position: absolute;
    inset: 0;
    background: radial-gradient(
      120% 90% at 0% 100%,
      color-mix(in srgb, var(--tile) 22%, transparent) 0%,
      transparent 60%
    );
  }

  .tile-icon {
    position: absolute;
    top: 16px;
    left: 16px;
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border-radius: 50%;
    background: var(--tile);
    color: var(--on-accent);
  }

  .tile-text {
    position: absolute;
    right: 16px;
    bottom: 16px;
    left: 16px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .tile-title {
    font-family: var(--font-display);
    font-size: var(--font-size-h4);
    font-weight: 700;
    line-height: 1.05;
    letter-spacing: var(--tracking-display);
  }

  .tile-hint {
    color: var(--text-muted);
    font-size: var(--font-size-md);
    font-weight: 500;
  }
</style>
