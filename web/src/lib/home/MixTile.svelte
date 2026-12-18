<script lang="ts">
  import Cover from '../components/Cover.svelte';
  import { placeholder } from '../components/cover';
  import { m } from '../paraglide/messages';
  import PageState from '../shell/PageState.svelte';
  import { albumCover, mixText, type Mix } from './home';
  import { playMix } from './queries';
  import RoundPlay from './RoundPlay.svelte';
  import Tile from './Tile.svelte';

  /**
   * "Album in evidenza": the mixes of today, the featured one first, one at a time,
   * with its badge, its chips and "Riproduci"; the dots show the others. While the mixes load, or
   * when they fail, the tile says so instead of showing none.
   */
  let {
    rows = 2,
    mixes = [],
    loading = false,
    error = false,
    onretry
  }: {
    rows?: number;
    mixes?: Mix[];
    loading?: boolean;
    error?: boolean;
    onretry: () => void;
  } = $props();
  let picked = $state(0);
  const at = $derived(mixes.length ? picked % mixes.length : 0);
  const mix = $derived(mixes[at]);
  const text = $derived(mix && mixText(mix));
  // Four squares: the covers of the mix, then placeholders.
  const squares = $derived(mix ? Array.from({ length: 4 }, (_, i) => mix.covers[i] ?? null) : []);
</script>

<Tile label={m.home_featured()} span={7} {rows} glow={text ? placeholder(text.title) : undefined}>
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
  <PageState {loading} {error} {onretry}>
    {#if mix && text}
      <p class="badge">{text.badge}</p>
      <div class="body">
        <div class="art">
          <div class="covers">
            {#each squares as cover, i (i)}
              <Cover
                src={cover ? albumCover(cover.album_id, cover.cover_hash, 256) : undefined}
                seed={`${text.title} ${cover?.album_id ?? i}`}
              />
            {/each}
          </div>
          <span class="play">
            <RoundPlay
              label={m.action_play({ title: text.title })}
              size={60}
              onclick={() => void playMix(mix)}
            />
          </span>
        </div>
        <div class="text">
          <h3>{text.title}</h3>
          <p class="hint">{text.hint}</p>
          <p class="meta">{m.tracks_count({ count: mix.track_count })}</p>
          <div class="chips">
            <span class="chip">{m.home_mix_chip()}</span>
            <span class="chip outline">{m.home_mix_daily()}</span>
          </div>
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
    gap: 2px;
  }

  .dots button {
    display: grid;
    place-items: center;
    width: 32px;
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
    flex: 0 1 300px;
    min-width: 0;
  }

  .covers {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    overflow: hidden;
    border-radius: 18px;
    box-shadow: var(--shadow-cover);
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
  }

  .empty h3 {
    font-size: var(--font-size-h2);
  }

  .hint {
    margin: 0;
    color: var(--text-2);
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
