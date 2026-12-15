<script lang="ts">
  import type { components } from '../api/schema';
  import { formatHours, formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';

  /** The "Riepilogo della libreria" of the Albums page: albums, tracks, hours of music and artists. */
  let { summary }: { summary: components['schemas']['LibrarySummary'] } = $props();

  const facts = $derived([
    [m.albums_summary_albums(), formatNumber(summary.albums)],
    [m.albums_summary_tracks(), formatNumber(summary.tracks)],
    [m.albums_summary_hours(), formatHours(summary.duration_ms)],
    [m.albums_summary_artists(), formatNumber(summary.artists)]
  ] as const);
</script>

<dl aria-label={m.albums_summary()}>
  {#each facts as [label, value] (label)}
    <div>
      <dt>{label}</dt>
      <dd class="num">{value}</dd>
    </div>
  {/each}
</dl>

<style>
  dl {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(160px, 100%), 1fr));
    column-gap: 24px;
    margin: 0;
    border-top: 1px solid var(--white-14);
  }

  div {
    padding: 16px 0 18px;
    border-bottom: 1px solid var(--white-08);
  }

  dt {
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  dd {
    margin: 6px 0 0;
    font-family: var(--font-display);
    font-size: var(--font-size-stat);
    font-weight: 700;
    line-height: 1;
    letter-spacing: var(--tracking-display);
  }
</style>
