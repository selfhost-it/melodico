<script lang="ts" module>
  import { m } from '../paraglide/messages';
  import { getLocale } from '../paraglide/runtime';

  // "3 stelle" for each star of each row: a plural message costs more than a lookup.
  const starLabels: Record<string, string> = {};
  const starLabel = (count: number) =>
    (starLabels[`${getLocale()}:${count}`] ??= m.rating_stars({ count }));
</script>

<script lang="ts">
  import { resolve } from '$app/paths';
  import { can, menu } from '../actions/actions';
  import { rate, setFavorite, shown } from '../actions/userdata.svelte';
  import type { components } from '../api/schema';
  import Badge from '../components/Badge.svelte';
  import Cover from '../components/Cover.svelte';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import FavoriteHeart from '../components/FavoriteHeart.svelte';
  import Icon from '../components/Icon.svelte';
  import StarRating from '../components/StarRating.svelte';
  import { formatClock, formatNumber, formatRelative } from '../i18n/format';
  import type { Kind } from './columns';
  import { qualityOf } from './quality';

  type Track = components['schemas']['Track'];
  type Me = components['schemas']['Me'];

  /** One cell of a row of the tracks table. */
  let {
    track,
    kind,
    tabindex,
    me,
    onplay
  }: { track: Track; kind: Kind; tabindex: number; me: Me | undefined; onplay: () => void } =
    $props();

  const { title } = $derived(track);
  const off = $derived(shown('track', track.id, 'disabled', track.disabled));
  // StarRating and FavoriteHeart as actions/Rating and actions/Favorite use them, with the user of the
  // table: one query of the user for each row weighs on the scroll of 100,000 rows.
  const contribute = $derived(can(me).contribute);
  const favorite = $derived(shown('track', track.id, 'favorite', track.favorite));
  const artists = $derived(track.artists.map((a) => a.name).join(', '));
  const guests = $derived(track.guests.map((a) => a.name).join(', '));
  const date = (seconds: number) => formatRelative(new Date(seconds * 1000));
</script>

{#if kind === 'play'}
  <span class="play">
    <Cover
      src={track.cover_hash
        ? `/api/images/album/${track.album_id}?size=64&v=${track.cover_hash}`
        : undefined}
      seed={track.album}
    />
    <button
      type="button"
      {tabindex}
      aria-label={off ? m.tracks_play_disabled({ title }) : m.action_play({ title })}
      aria-disabled={off}
      onclick={() => !off && onplay()}
    >
      <Icon name="play" size={18} />
    </button>
  </span>
{:else if kind === 'title'}
  <span class="title">
    <span class="name">
      <span class="text">{title}</span>
      {#if off}<Badge>{m.tracks_disabled_badge()}</Badge>{/if}
    </span>
    {#if track.artists[0]}
      <a
        class="sub"
        href={resolve('/(app)/artists/[id]', { id: String(track.artists[0].id) })}
        {tabindex}
      >
        {guests ? m.tracks_with_guests({ artists, guests }) : artists}
      </a>
    {/if}
  </span>
{:else if kind === 'album'}
  <a class="sub" href={resolve('/(app)/albums/[id]', { id: String(track.album_id) })} {tabindex}>
    {track.album}
  </a>
{:else if kind === 'rating'}
  <span class="rating">
    {#if contribute}
      <StarRating
        value={shown('track', track.id, 'rating', track.rating ?? null) ?? 0}
        label={m.action_rating_for({ title })}
        {starLabel}
        size={16}
        {tabindex}
        onchange={(value) => void rate('track', track.id, value || null)}
      />
    {/if}
  </span>
{:else if kind === 'plays'}
  {formatNumber(track.plays)}
{:else if kind === 'last_played'}
  {track.last_played_at ? date(track.last_played_at) : m.tracks_never()}
{:else if kind === 'genre'}
  {track.genres[0]?.name ?? ''}
{:else if kind === 'year'}
  {track.year ?? ''}
{:else if kind === 'added'}
  {date(track.added_at)}
{:else if kind === 'duration'}
  {formatClock(track.duration_ms / 1000)}
{:else if kind === 'quality'}
  {@const q = qualityOf(track.quality, track.file_size)}
  <span class="quality" class:hires={track.quality.hires}>
    <span class="format">
      <span>{q.codec}</span>
      {#if q.depth}<span>{q.depth}</span>{/if}
    </span>
    <span class="detail">{q.detail}</span>
  </span>
{:else}
  <span class="actions">
    {#if contribute}
      <FavoriteHeart
        pressed={favorite}
        label={favorite ? m.action_favorite_remove({ title }) : m.action_favorite_add({ title })}
        {tabindex}
        onchange={(on) => void setFavorite('track', track.id, on)}
      />
    {/if}
    <DropdownMenu
      label={m.action_more({ title })}
      {tabindex}
      {...menu({ kind: 'track', track }, me)}
    />
  </span>
{/if}

<style>
  .play {
    position: relative;
    display: block;
    width: 40px;
  }

  .play :global(.cover) {
    border-radius: var(--radius-sm);
    box-shadow: none;
  }

  .play button {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--scrim);
    color: var(--text-strong);
    cursor: pointer;
    opacity: 0;
  }

  :global(.row:hover) .play button,
  .play button:focus-visible {
    opacity: 1;
  }

  .play button[aria-disabled='true'] {
    cursor: default;
  }

  .title,
  .quality {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .text,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .text {
    color: var(--text);
    font-weight: 600;
  }

  :global(.row.current) .text {
    color: var(--accent);
  }

  :global(.row.off) .text {
    color: var(--text-muted);
  }

  .sub {
    color: var(--text-muted);
    text-decoration: none;
  }

  .sub:hover {
    color: var(--text);
    text-decoration: underline;
  }

  .rating :global(.star) {
    min-width: 26px;
    min-height: 26px;
  }

  .format {
    display: flex;
    gap: var(--space-1);
    font-size: var(--font-size-xs);
    font-weight: 600;
  }

  .format span {
    padding: 0 5px;
    border: 1px solid var(--white-24);
    border-radius: var(--radius-xs);
  }

  .hires .format span {
    border-color: var(--accent);
    color: var(--accent);
  }

  .detail {
    color: var(--text-muted);
    font-size: var(--font-size-xs);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-1);
  }
</style>
