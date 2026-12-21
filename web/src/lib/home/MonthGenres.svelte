<script lang="ts">
  import type { components } from '../api/schema';
  import { m } from '../paraglide/messages';
  import { genreSlices } from './home';
  let { month }: { month: components['schemas']['MonthGenres'] } = $props();
  const colors = [
    'var(--accent)',
    'var(--second, #8c9bff)',
    '#f2c14e',
    '#f78154',
    'var(--icon-off)'
  ];
  const slices = $derived(genreSlices(month.genres, month.plays));
</script>

<div class="genres">
  <h3>{m.home_genres()}</h3>
  {#if slices.length}
    <div class="bar" aria-hidden="true">
      {#each slices as slice, i (i)}
        <span style:flex={slice.percent} style:background={colors[i]}></span>
      {/each}
    </div>
    <ul>
      {#each slices as slice, i (i)}
        <li>
          <span class="key" style:background={colors[i]}></span>
          {slice.name ?? m.home_genres_other()}<span class="num">{slice.percent}%</span>
        </li>
      {/each}
    </ul>
  {:else}
    <p>{m.home_month_empty()}</p>
  {/if}
</div>

<style>
  .genres {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
  :global([data-accent='periwinkle']) .genres {
    --second: var(--accent-lime);
  }
  h3 {
    margin: 0;
    font: 600 var(--font-size-xs) var(--font-ui);
    text-transform: uppercase;
    letter-spacing: 0.14em;
  }
  .bar {
    display: flex;
    gap: 2px;
    height: 10px;
    border-radius: 5px;
    overflow: hidden;
    margin-top: 12px;
  }
  p,
  ul {
    margin: 10px 0 0;
  }
  ul {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 16px;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-3);
    overflow-wrap: anywhere;
  }
  .key {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }
  .num {
    margin-left: auto;
    color: var(--text-muted);
  }
</style>
