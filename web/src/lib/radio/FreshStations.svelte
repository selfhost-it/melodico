<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import Chip from '../components/Chip.svelte';
  import { m } from '../paraglide/messages';
  import {
    continentName,
    countryName,
    fresh,
    genreOf,
    genres,
    radioKey,
    type Spot
  } from './catalog';
  import StationRow from './StationRow.svelte';
  import type { Snippet } from 'svelte';
  import type { Station } from './catalog';

  /** "Nuove stazioni da scoprire": the stations never heard of the spot of the map, by genre. */
  let { spot, actions: actionsOf }: { spot: Spot; actions?: Snippet<[Station]> } = $props();

  const list = createQuery(() => ({
    queryKey: [
      ...radioKey,
      'fresh',
      spot.continent ?? null,
      spot.place?.countrycode ?? null,
      spot.place?.place ?? null
    ],
    queryFn: () => fresh(spot)
  }));
  let genre = $state<string | null>(null);
  $effect(() => {
    void spot;
    genre = null;
  });
  const all = $derived(list.data ?? []);
  const shown = $derived(genre ? all.filter((s) => genreOf(s) === genre) : all);
  const title = $derived(
    spot.place
      ? m.radio_fresh_in_place({ place: spot.place.place ?? countryName(spot.place.countrycode) })
      : spot.continent
        ? m.radio_fresh_in_continent({ continent: continentName(spot.continent) })
        : m.radio_fresh_title()
  );
</script>

<section class="fresh" aria-labelledby="radio-fresh">
  <p class="eyebrow">{m.radio_fresh_eyebrow()}</p>
  <h2 id="radio-fresh">{title}</h2>
  {#if all.length}
    <div class="chips" role="group" aria-label={m.radio_genres()}>
      <Chip pressed={genre === null} onclick={() => (genre = null)}>{m.radio_genre_all()}</Chip>
      {#each genres(all) as g (g)}
        <Chip pressed={genre === g} onclick={() => (genre = g)}>{g}</Chip>
      {/each}
    </div>
    <ul>
      {#each shown as station (station.id)}
        <li>
          <StationRow {station}>
            {#snippet actions()}{@render actionsOf?.(station)}{/snippet}
          </StationRow>
        </li>
      {/each}
    </ul>
  {:else if list.isSuccess}
    <p class="empty">{m.radio_fresh_empty()}</p>
  {/if}
</section>

<style>
  .fresh {
    margin-top: var(--space-10);
  }

  .eyebrow {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  h2 {
    margin: var(--space-1) 0 var(--space-4);
    font-size: var(--font-size-h3);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-bottom: var(--space-4);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(320px, 100%), 1fr));
    gap: var(--space-1) var(--space-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .empty {
    color: var(--text-muted);
  }
</style>
