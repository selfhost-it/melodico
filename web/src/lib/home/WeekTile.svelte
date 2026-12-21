<script lang="ts">
  import { resolve } from '$app/paths';
  import type { components } from '../api/schema';
  import ArtistImage from '../artists/ArtistImage.svelte';
  import Cover from '../components/Cover.svelte';
  import { formatDuration, formatHours } from '../i18n/format';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import { albumCover, formatChange } from './home';
  import MonthGenres from './MonthGenres.svelte';
  import WeekLine from './WeekLine.svelte';
  import Tile from './Tile.svelte';

  type Home = components['schemas']['Home'];

  /**
   * "La tua settimana": the time listened since Monday against the week before, then
   * the artist and the album played most this month.
   */
  let { home }: { home: Home } = $props();
  const week = $derived(home.week);
  const artist = $derived(home.artist_of_month);
  const album = $derived(home.album_of_month);
  const stats = $derived.by(() => {
    const { albums, tracks, duration_ms, lossless_percent } = home.library;
    return [
      m.albums_count({ count: albums }),
      m.tracks_count({ count: tracks }),
      m.hours_count({ count: Math.round(duration_ms / 3600000), hours: formatHours(duration_ms) }),
      m.home_lossless({ percent: lossless_percent })
    ].join(' · ');
  });
</script>

<Tile label={m.home_week()} compact>
  <p class="total">
    <span class="time">{formatDuration(week.listened_ms / 1000)}</span>
    {#if week.change_percent != null}
      <span class="change" class:down={week.change_percent < 0}>
        {formatChange(week.change_percent)}
        <span class="visually-hidden">{m.home_week_versus()}</span>
      </span>
    {/if}
  </p>
  <WeekLine days={week.days_ms} dayIndex={week.day_index} />
  <div class="month">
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
        {#if album}<Cover
            src={albumCover(album.id, album.cover_hash, 256)}
            seed={album.title}
          />{/if}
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
  </div>
  <MonthGenres month={home.genres_of_month} />
  <p class="library">{m.home_library({ stats })}</p>
</Tile>

<style>
  .total {
    display: flex;
    align-items: baseline;
    gap: 10px;
    margin: -8px 0 0;
    flex-wrap: wrap;
    color: var(--text);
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

  .month {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 14px 0;
    border-block: 1px solid var(--white-08);
  }
  .library {
    margin-top: auto;
  }

  .row {
    position: relative;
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

  a::after {
    content: '';
    position: absolute;
    inset: 0;
  }
  .text p {
    overflow-wrap: anywhere;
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
