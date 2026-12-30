<script lang="ts">
  import { canEditCatalog } from '../users/rights';
  import { resolve } from '$app/paths';
  import type { Snippet } from 'svelte';
  import { can, menu, play, type Target } from '../actions/actions';
  import Favorite from '../actions/Favorite.svelte';
  import Rating from '../actions/Rating.svelte';
  import Button from '../components/Button.svelte';
  import Cover from '../components/Cover.svelte';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import type { MenuItem } from '../components/menu';
  import RestoreFiles from '../deezer/RestoreFiles.svelte';
  import { formatDuration } from '../i18n/format';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import { meQuery, prefsQuery, serverQuery } from '../shell/session';
  import { coverUrl, formatAverage, formatOf, type Album } from './album';

  /**
   * The top of the album page: the cover over its "ambient" background, kind and genre,
   * title, artist, year, length and format, the ratings, and the actions. `actions` adds buttons
   * after "Casuale"; `onshuffle` plays the album shuffled. "Altre azioni" ends with "Annulla
   * importazione Deezer" on an album imported from Deezer, for an admin with Music access.
   */
  let { album, onshuffle, actions }: { album: Album; onshuffle: () => void; actions?: Snippet } =
    $props();

  const me = meQuery();
  const prefs = prefsQuery();
  const server = serverQuery();
  const target: Target = $derived({
    kind: 'album',
    id: album.id,
    title: album.title,
    artist_id: album.artist_id,
    cover_hash: album.cover_hash
  });
  const cover = $derived(coverUrl(album, 512));
  const genre = $derived(album.genres.find((g) => g.primary)?.name ?? album.genres[0]?.name);
  const seed = $derived(album.title);

  let undoing = $state(false);
  const imported = $derived(album.deezer_id != null && canEditCatalog(me.data, 'music'));
  const more = $derived.by(() => {
    const shared = menu(target, me.data, server.data?.features);
    const undo: MenuItem = {
      label: m.deezer_undo(),
      icon: 'reset',
      onSelect: () => (undoing = true)
    };
    return imported ? { ...shared, items: [...shared.items, undo] } : shared;
  });
</script>

<svelte:head><title>{m.page_title({ page: album.title })}</title></svelte:head>

<section class="hero" aria-labelledby="album-title">
  {#if (prefs.data?.ambient ?? true) && album.ambient_color}
    <div class="ambient" aria-hidden="true" style:--ambient={album.ambient_color}></div>
  {/if}
  <div class="body">
    <div class="cover"><Cover src={cover} {seed} /></div>
    <div class="info">
      <p class="kind">{genre ? m.album_kind({ genre }) : m.page_album()}</p>
      <h1 id="album-title" class="page-title" tabindex="-1">{album.title}</h1>
      <p class="meta">
        {#if album.artist && album.artist_id != null}
          <a class="artist" href={resolve('/(app)/artists/[id]', { id: String(album.artist_id) })}>
            {artistName(album.artist)}
          </a>
        {:else if album.artist}
          <span class="artist">{artistName(album.artist)}</span>
        {/if}
        {#if album.year}<span aria-hidden="true">·</span><span>{album.year}</span>{/if}
        <span aria-hidden="true">·</span>
        <span>
          {m.album_length({
            count: album.track_count,
            duration: formatDuration(album.duration_ms / 1000)
          })}
        </span>
        {#if album.format}<span class="format">{formatOf(album.format)}</span>{/if}
      </p>
      {#if can(me.data).contribute}
        <div class="ratings">
          <div class="stat">
            <p class="label">{m.album_your_rating()}</p>
            <Rating
              kind="album"
              id={album.id}
              title={album.title}
              rating={album.rating}
              label={m.album_rating()}
              size={26}
            />
          </div>
          <div class="stat">
            <p class="label">{m.album_track_average()}</p>
            <p class="average">
              <span class="value">{formatAverage(album.track_rating)}</span>
              <span>
                {m.album_rated_of({ rated: album.rated_count, count: album.track_count })}
              </span>
            </p>
          </div>
        </div>
      {/if}
      <div class="actions">
        <Button variant="primary" size="lg" icon="play" onclick={() => void play(target)}>
          {m.album_play()}
        </Button>
        <Button size="lg" icon="shuffle" onclick={onshuffle}>{m.album_shuffle()}</Button>
        {@render actions?.()}
        <Favorite kind="album" id={album.id} title={album.title} favorite={album.favorite} />
        <DropdownMenu label={m.action_more({ title: album.title })} {...more} />
      </div>
      {#if imported}<RestoreFiles albumId={album.id} bind:open={undoing} />{/if}
    </div>
  </div>
</section>

<style>
  .hero {
    container: album-hero / inline-size;
    position: relative;
    overflow: hidden;
    isolation: isolate;
    border-radius: var(--radius-island);
    background: var(--surface-raised);
  }

  /* The color of the cover, darkened for light text by the server (docs/images.md), fading to black. */
  .ambient {
    position: absolute;
    inset: 0;
    z-index: -1;
    background: linear-gradient(
      135deg,
      var(--ambient) 0%,
      color-mix(in srgb, var(--ambient) 45%, var(--bg)) 100%
    );
  }

  /* The cover stays at the top beside the title, however tall the column of the title grows. */
  .body {
    display: flex;
    align-items: flex-start;
    gap: 36px;
    padding: 36px;
  }

  /* In a narrow header the cover shrinks, down to 128 px, to leave about 320 px to the title. */
  .cover {
    flex: none;
    width: clamp(128px, 100% - 356px, 264px);
    --shadow-card: 0 30px 60px rgba(0, 0, 0, 0.5);
  }

  .info {
    container-type: inline-size;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  p {
    margin: 0;
  }

  .kind,
  .label {
    font-size: var(--font-size-sm);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--text-2);
  }

  .label {
    letter-spacing: 0.1em;
    color: var(--text-3);
  }

  h1 {
    margin: 0;
    font-family: var(--font-display);
    /* At most 13% of its column: a long word, such as "Communication", fits on one line. */
    font-size: clamp(2.5rem, min(6vw, 13cqw), var(--font-size-hero));
    line-height: 0.92;
    font-weight: 700;
    letter-spacing: -0.04em;
    overflow-wrap: anywhere;
    outline: none;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--font-size-xl);
    color: var(--text-2);
  }

  .artist {
    font-weight: 600;
    color: var(--text);
  }

  .format {
    margin-left: var(--space-1);
    padding: 3px 9px;
    border: 1px solid var(--white-30);
    border-radius: var(--radius-full);
    font-size: var(--font-size-sm);
    font-weight: 600;
  }

  .ratings {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--space-4) var(--space-10);
    margin-top: var(--space-1);
  }

  .stat {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .stat :global(.stars) {
    margin-left: -6px;
  }

  .average {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    padding-bottom: 6px;
    font-size: var(--font-size-md);
    color: var(--text-3);
  }

  .value {
    font-family: var(--font-display);
    font-size: var(--font-size-h2);
    font-weight: 700;
    line-height: 1;
    color: var(--text);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
    margin-top: 6px;
  }

  /* On a phone, or beside the sidebar of a small window, the actions fit in two rows: smaller buttons, less
     room around them. */
  @container album-hero (max-width: 720px) {
    .body {
      gap: 24px;
      padding: 20px;
    }

    .actions {
      gap: var(--space-2);
    }

    .actions :global(.btn-lg) {
      min-height: var(--control-height);
      padding: 0 var(--space-4);
      font-size: var(--font-size-base);
    }

    .actions :global(.btn-icon.btn-lg) {
      width: var(--control-height);
    }
  }

  /* On a phone the cover goes above the title. */
  @media (max-width: 600px) {
    .body {
      flex-wrap: wrap;
    }

    .cover {
      width: min(264px, 100%);
    }

    .info {
      flex-basis: 100%;
    }
  }
</style>
