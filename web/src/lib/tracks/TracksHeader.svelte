<script lang="ts">
  import type { components } from '../api/schema';
  import Button from '../components/Button.svelte';
  import { formatHours, formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';

  type Summary = components['schemas']['LibrarySummary'];

  /**
   * The head of the Tracks page: the library in numbers, "Riproduci" and "Casuale". A listener
   * (`contribute` false) has no favorites to count.
   */
  let {
    summary,
    favorites,
    contribute,
    onplay,
    onshuffle
  }: {
    summary: Summary | undefined;
    favorites: number | undefined;
    contribute: boolean;
    onplay: () => void;
    onshuffle: () => void;
  } = $props();

  const count = (value: number | undefined) => (value === undefined ? '–' : formatNumber(value));
  const facts = $derived([
    [m.tracks_summary_tracks(), count(summary?.tracks)],
    [m.tracks_summary_hours(), summary ? formatHours(summary.duration_ms) : '–'],
    [m.tracks_summary_artists(), count(summary?.artists)],
    ...(contribute ? [[m.tracks_summary_favorites(), count(favorites)] as const] : [])
  ] as const);
</script>

<div class="head">
  <dl>
    {#each facts as [label, value] (label)}
      <div>
        <dt>{label}</dt>
        <dd class="num">{value}</dd>
      </div>
    {/each}
  </dl>
  <div class="buttons">
    <Button variant="primary" icon="play" onclick={onplay}>{m.tracks_play_all()}</Button>
    <Button icon="shuffle" onclick={onshuffle}>{m.tracks_shuffle()}</Button>
  </div>
</div>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: var(--space-6);
    margin-bottom: var(--space-6);
  }

  dl {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-8);
    margin: 0;
  }

  dt {
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  dd {
    margin: var(--space-1) 0 0;
    font-size: var(--font-size-xl);
    font-weight: 700;
  }

  .buttons {
    display: flex;
    gap: var(--space-3);
  }
</style>
