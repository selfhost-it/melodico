<script lang="ts">
  import { resolve } from '$app/paths';
  import { currentAlbum, nowOf, toggle } from '../albums/now';
  import { artistName } from '../i18n/names';
  import Mosaic from './Mosaic.svelte';
  import Cover from '../components/Cover.svelte';
  import { placeholder } from '../components/cover';
  import { m } from '../paraglide/messages';
  import PageState from '../shell/PageState.svelte';
  import { albumCover, mixText, type Mix } from './home';
  import { firstAlbumQuery, playMix } from './queries';
  import RoundPlay from './RoundPlay.svelte';
  import Tile from './Tile.svelte';

  /**
   * "Album in evidenza": the mixes of today, the featured one first, one at a time,
   * with its badge, its chips and "Riproduci"; the dots show the others. While the mixes load, or
   * when they fail, the tile says so instead of showing none.
   */
  let {
    mixes = [],
    loading = false,
    error = false,
    onretry
  }: {
    mixes?: Mix[];
    loading?: boolean;
    error?: boolean;
    onretry: () => void;
  } = $props();
  let picked = $state(0);
  const at = $derived(mixes.length ? picked % mixes.length : 0);
  const mix = $derived(mixes[at]);
  const fallback = $derived(!loading && !error && !mix);
  const first = firstAlbumQuery(() => fallback);
  const album = $derived(fallback ? first.data : null);
  const now = $derived(album ? nowOf(album.id, currentAlbum()) : undefined);
  const playing = $derived(now === 'playing');
  const text = $derived(
    mix
      ? mixText(mix)
      : album
        ? {
            title: album.title,
            hint: artistName(album.artist),
            badge: m.home_featured_album()
          }
        : null
  );
  const color = $derived(mix?.covers[0]?.dominant_color ?? album?.dominant_color);
  const glow = $derived(
    color ? `linear-gradient(${color}, ${color})` : text ? placeholder(text.title) : undefined
  );
</script>

<Tile label={m.home_featured()} {glow}>
  {#snippet aside()}
    {#if mixes.length > 1}
      <div class="dots" role="group" aria-label={m.home_featured()}>
        {#each mixes as other, i (other.kind)}
          <button
            type="button"
            aria-label={m.home_featured_show({ title: mixText(other).title })}
            aria-pressed={i === at}
            onclick={() => (picked = i)}
          >
            <span></span>
          </button>
        {/each}
      </div>
    {/if}
  {/snippet}
  <PageState
    loading={loading || (fallback && first.isPending)}
    error={error || (fallback && first.isError)}
    onretry={fallback ? () => first.refetch() : onretry}
  >
    {#if text}
      <p class="badge">{text.badge}</p>
      <div class="body">
        <div class="art">
          <div class="covers">
            {#if album}
              <Cover src={albumCover(album.id, album.cover_hash, 512)} seed={album.title} />
            {:else if mix}
              <Mosaic {mix} />
            {/if}
          </div>
          <span class="play">
            <RoundPlay
              label={playing
                ? m.action_pause({ title: text.title })
                : m.action_play({ title: text.title })}
              icon={playing ? 'pause' : 'play'}
              size={60}
              onclick={() => (album ? toggle({ ...album, kind: 'album' }, now) : void playMix(mix))}
            />
          </span>
        </div>
        <div class="text">
          <h3>
            {#if album}<a href={resolve('/(app)/albums/[id]', { id: String(album.id) })}>
                {text.title}
              </a>{:else}{text.title}{/if}
          </h3>
          {#if text.hint}<p class="hint">{text.hint}</p>{/if}
          <p class="meta">{m.tracks_count({ count: album?.track_count ?? mix.track_count })}</p>
          {#if mix}
            <div class="chips">
              <span class="chip">{m.home_mix_chip()}</span>
              <span class="chip outline">{m.home_mix_daily()}</span>
            </div>
          {/if}
        </div>
      </div>
    {:else}
      <div class="empty">
        <h3>{m.home_mix_empty_title()}</h3>
        <p class="hint">{m.home_mix_empty()}</p>
      </div>
    {/if}
  </PageState>
</Tile>

<style>
  .dots {
    display: flex;
  }

  .dots button {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border: 0;
    background: none;
    cursor: pointer;
  }

  .dots span {
    width: 6px;
    height: 6px;
    border-radius: 3px;
    background: var(--white-40);
    transition: width 0.3s ease;
  }

  .dots [aria-pressed='true'] span {
    width: 22px;
    background: var(--text);
  }

  .badge {
    margin: calc(-1 * var(--space-2)) 0 0;
    color: var(--text-2);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  .body {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 28px;
  }

  .art {
    position: relative;
    flex: 0 1 252px;
    max-width: 252px;
    min-width: 0;
  }

  .covers {
    overflow: hidden;
    border-radius: 18px;
    box-shadow: 0 30px 60px rgb(0 0 0 / 0.5);
  }

  .covers :global(.cover) {
    border-radius: 0;
    box-shadow: none;
  }

  .play {
    position: absolute;
    right: 14px;
    bottom: 14px;
  }

  .text,
  .empty {
    display: flex;
    flex: 1 1 220px;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
  }

  h3 {
    margin: 0;
    font-size: 2.875rem;
    line-height: 0.95;
    text-wrap: balance;
    overflow-wrap: anywhere;
    letter-spacing: -0.03em;
  }
  h3 a {
    display: inline-block;
    min-height: 44px;
  }

  .empty h3 {
    font-size: var(--font-size-h2);
  }

  .hint {
    margin: 0;
    color: var(--text-2);
    overflow-wrap: anywhere;
    font-size: var(--font-size-lg);
  }

  .meta {
    margin: 0;
    color: var(--text-3);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .chip {
    padding: 4px 10px;
    border-radius: var(--radius-full);
    background: var(--white-12);
    font-size: var(--font-size-sm);
    font-weight: 600;
  }

  .outline {
    border: 1px solid var(--white-30);
    background: none;
  }
</style>
