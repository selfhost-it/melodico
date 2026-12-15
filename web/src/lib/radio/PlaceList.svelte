<script lang="ts">
  import { formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import {
    continentName,
    placeName,
    samePlace,
    type Overview,
    type Place,
    type Spot
  } from './catalog';

  /**
   * The map as nested lists, for the keyboard and the screen readers: the continents, and
   * under the open one its places. The stations of the choice are the list of the page.
   */
  let {
    overview,
    places,
    spot = $bindable()
  }: { overview: Overview; places?: Place[]; spot: Spot } = $props();
</script>

<details class="browse">
  <summary>{m.radio_browse_list()}</summary>
  <ul class="continents">
    {#each overview.continents as c (c.code)}
      <li>
        <button
          type="button"
          class="item"
          aria-expanded={spot.continent === c.code}
          onclick={() => (spot = spot.continent === c.code ? {} : { continent: c.code })}
        >
          {continentName(c.code)} <span class="num">{formatNumber(c.stations)}</span>
        </button>
        {#if spot.continent === c.code && places}
          <ul aria-label={m.radio_places_of({ continent: continentName(c.code) })}>
            {#each places as p (p.countrycode + (p.place ?? ''))}
              <li>
                <button
                  type="button"
                  class="item"
                  aria-pressed={samePlace(p, spot.place)}
                  onclick={() => (spot = { continent: c.code, place: p })}
                >
                  {placeName(p)} <span class="num">{formatNumber(p.stations)}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </li>
    {/each}
  </ul>
</details>

<style>
  .browse {
    margin-top: var(--space-3);
  }

  summary {
    width: fit-content;
    color: var(--text-2);
    font-weight: 600;
    cursor: pointer;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .continents {
    display: grid;
    gap: var(--space-1);
    margin-top: var(--space-3);
  }

  ul ul {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    padding: var(--space-2) 0 var(--space-3) var(--space-4);
  }

  .item {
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

  .item[aria-expanded='true'],
  .item[aria-pressed='true'] {
    border-color: var(--text);
  }

  .num {
    color: var(--text-muted);
  }
</style>
