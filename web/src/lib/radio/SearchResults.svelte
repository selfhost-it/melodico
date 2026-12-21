<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { countryOf, placeName, radioKey, type Overview, type Place } from './catalog';
  import { search } from './mine';
  import StationActions from './StationActions.svelte';
  import StationRow from './StationRow.svelte';

  /** What "Cerca un luogo o una stazione" finds: places, which open on the map, and stations. */
  let {
    q,
    overview,
    onplace
  }: { q: string; overview?: Overview; onplace: (place: Place) => void } = $props();
  /** Where `onplace` leads: a place without a name opens its country, with all its stations. */
  const stations = (p: Place) =>
    (!p.place && overview && countryOf(overview, p.countrycode)?.stations) || p.stations;
  const found = createQuery(() => ({
    queryKey: [...radioKey, 'search', q],
    queryFn: () => search(q)
  }));
</script>

<section class="results" aria-labelledby="radio-results">
  <h2 id="radio-results">{m.radio_results({ q })}</h2>
  {#if found.data}
    {#if found.data.places.length}
      <ul class="places" aria-label={m.radio_results_places()}>
        {#each found.data.places as p (p.countrycode + (p.place ?? ''))}
          <li>
            <button type="button" class="place" onclick={() => onplace(p)}>
              {placeName(p)} <span class="num">{formatNumber(stations(p))}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if found.data.stations.length}
      <ul class="stations" aria-label={m.radio_results_stations()}>
        {#each found.data.stations as station (station.id)}
          <li>
            <StationRow {station}>
              {#snippet actions()}<StationActions {station} list={found.data?.stations} />{/snippet}
            </StationRow>
          </li>
        {/each}
      </ul>
    {/if}
    {#if !found.data.places.length && !found.data.stations.length}
      <p class="empty">{m.radio_results_none()}</p>
    {/if}
  {/if}
</section>

<style>
  .results {
    margin-bottom: var(--space-10);
  }

  h2 {
    margin: 0 0 var(--space-4);
    font-size: var(--font-size-h3);
  }

  ul {
    margin: 0 0 var(--space-4);
    padding: 0;
    list-style: none;
  }

  .places {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .place {
    display: inline-flex;
    gap: var(--space-2);
    padding: 6px 12px;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-full);
    background: var(--white-04);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }

  .num,
  .empty {
    color: var(--text-muted);
  }

  .stations {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(320px, 100%), 1fr));
    gap: var(--space-1) var(--space-4);
  }
</style>
