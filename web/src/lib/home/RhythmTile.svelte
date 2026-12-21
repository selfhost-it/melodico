<script lang="ts">
  import type { components } from '../api/schema';
  import { formatDuration } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { dayTotals, heatLevel, peakText, weekdays } from './home';
  import Tile from './Tile.svelte';

  type Rhythm = components['schemas']['Rhythm'];

  /**
   * "Il tuo ritmo di ascolto": the minutes of the last 8 weeks by day and hour, in
   * five shades of the accent against the busiest hour. Its text alternative, for screen readers,
   * gives the minutes of each day and the hour with the most.
   */
  let { rhythm }: { rhythm: Rhythm } = $props();
  const max = $derived(Math.max(0, ...rhythm.heatmap.flat()));
  const short = $derived(weekdays('narrow'));
  const long = $derived(weekdays('long'));
  const totals = $derived(dayTotals(rhythm.heatmap));
  const peak = $derived(rhythm.peak);
  const when = $derived(peak ? peakText(peak) : '');
  const levels = [0, 1, 2, 3, 4];
  // The hours under the map, each over the columns up to the next one.
  const axis = [
    [0, 6],
    [6, 6],
    [12, 6],
    [18, 5],
    [23, 1]
  ];
</script>

<Tile label={m.home_rhythm()}>
  {#snippet summary()}
    <p class="peak">
      {#if peak}{m.home_rhythm_lead()} <strong>{when}</strong>.{:else}{m.home_rhythm_empty()}{/if}
    </p>
  {/snippet}
  {#snippet aside()}
    <div class="legend" aria-hidden="true">
      {m.home_rhythm_less()}
      {#each levels as level (level)}<span class="cell" data-level={level}></span>{/each}
      {m.home_rhythm_more()}
    </div>
  {/snippet}
  <div class="map" role="img" aria-label={m.home_rhythm_map()}>
    {#each rhythm.heatmap as hours, day (day)}
      <div class="day">
        <span class="label">{short[day]}</span>
        {#each hours as minutes, hour (hour)}
          <span
            class="cell"
            data-level={heatLevel(minutes, max)}
            title={m.home_rhythm_cell({
              day: long[day],
              hour,
              time: formatDuration(minutes * 60)
            })}
          ></span>
        {/each}
      </div>
    {/each}
    <div class="hours">
      {#each axis as [hour, flex] (hour)}<span style:flex>{hour}</span>{/each}
    </div>
  </div>
  <ul class="visually-hidden" aria-label={m.home_rhythm_days()}>
    {#each totals as total, day (day)}
      <li>
        {total.hour === null
          ? m.home_rhythm_day_none({ day: long[day] })
          : m.home_rhythm_day({
              day: long[day],
              time: formatDuration(total.minutes * 60),
              at: m.home_rhythm_at({ hour: total.hour })
            })}
      </li>
    {/each}
  </ul>
</Tile>

<style>
  .legend {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
  }

  .legend .cell {
    width: 12px;
    height: 12px;
    border-radius: 3px;
  }

  .peak {
    margin: 6px 0 0;
    color: var(--text-2);
    font-size: var(--font-size-lg);
  }

  .map {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .day {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .label {
    flex: none;
    width: 22px;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
  }

  /* The 4 px of the design on a cell of 24 px, in proportion: a smaller cell, on a phone, stays a
     square instead of turning round. */
  .day .cell {
    flex: 1;
    aspect-ratio: 1;
    border-radius: 17%;
  }

  .cell {
    background: var(--white-05);
  }

  .cell[data-level='1'] {
    background: color-mix(in srgb, var(--accent) 22%, transparent);
  }

  .cell[data-level='2'] {
    background: color-mix(in srgb, var(--accent) 45%, transparent);
  }

  .cell[data-level='3'] {
    background: color-mix(in srgb, var(--accent) 70%, transparent);
  }

  .cell[data-level='4'] {
    background: var(--accent);
  }

  .hours {
    display: flex;
    padding-left: 26px;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
  }

  .hours span:last-child {
    text-align: right;
  }
</style>
