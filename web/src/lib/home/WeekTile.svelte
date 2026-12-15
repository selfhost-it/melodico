<script lang="ts">
  import { resolve } from '$app/paths';
  import type { components } from '../api/schema';
  import ArtistImage from '../artists/ArtistImage.svelte';
  import Cover from '../components/Cover.svelte';
  import { formatDuration } from '../i18n/format';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import { albumCover, formatChange } from './home';
  import Tile from './Tile.svelte';

  type Home = components['schemas']['Home'];

  /**
   * "Questa settimana": the time listened since Monday against the week before, then
   * the artist and the album played most this month.
   */
  let { home }: { home: Home } = $props();
  const week = $derived(home.week);
  const artist = $derived(home.artist_of_month);
  const album = $derived(home.album_of_month);
</script>

<Tile label={m.home_week()} span={4}>
  <p class="total">
    <span class="time">{formatDuration(week.listened_ms / 1000)}</span>
    {#if week.change_percent != null}
      <span class="change" class:down={week.change_percent < 0}>
        {formatChange(week.change_percent)}
        <span class="visually-hidden">{m.home_week_versus()}</span>
      </span>
    {/if}
  </p>
  <hr />
  <div class="row">
    <span class="picture">
      {#if artist}<ArtistImage
          id={artist.id}
          name={artist.name}
          image={artist.image}
          size={128}
        />{/if}
    </span>
    <div class="text">
      <h3>{m.home_artist_month()}</h3>
      {#if artist}
        <a href={resolve('/(app)/artists/[id]', { id: String(artist.id) })}>
          {artistName(artist.name)}
        </a>
        <p>{m.plays_count({ count: artist.plays })}</p>
      {:else}
        <p>{m.home_month_empty()}</p>
      {/if}
    </div>
  </div>
  <div class="row">
    <span class="cover">
      {#if album}<Cover src={albumCover(album.id, album.cover_hash, 256)} seed={album.title} />{/if}
    </span>
    <div class="text">
      <h3>{m.home_album_month()}</h3>
      {#if album}
        <a href={resolve('/(app)/albums/[id]', { id: String(album.id) })}>{album.title}</a>
        {#if album.artist}<p>{artistName(album.artist)}</p>{/if}
      {:else}
        <p>{m.home_month_empty()}</p>
      {/if}
    </div>
  </div>
</Tile>

<style>
  .total {
    display: flex;
    align-items: baseline;
    gap: 10px;
    margin: calc(-1 * var(--space-2)) 0 0;
  }

  .time {
    font-family: var(--font-display);
    font-size: var(--font-size-stat);
    font-weight: 700;
    line-height: 1;
    letter-spacing: var(--tracking-display);
  }

  .change {
    color: #7bd389;
    font-size: var(--font-size-sm);
    font-weight: 600;
  }

  .down {
    color: var(--danger-text);
  }

  hr {
    width: 100%;
    height: 1px;
    margin: 0;
    border: 0;
    background: var(--white-07);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .picture,
  .cover {
    position: relative;
    flex: 0 0 56px;
    width: 56px;
    height: 56px;
    overflow: hidden;
    background: var(--white-06);
  }

  .picture {
    border-radius: 50%;
  }

  .cover {
    border-radius: var(--radius-md);
  }

  .cover :global(.cover) {
    border-radius: 0;
    box-shadow: none;
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  h3 {
    margin: 0;
    color: var(--text-muted);
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }

  a {
    overflow: hidden;
    margin-top: 2px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  a:hover {
    text-decoration: underline;
  }

  p {
    margin: 1px 0 0;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
</style>
