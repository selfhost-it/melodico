<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import Chip from '../components/Chip.svelte';
  import { m } from '../paraglide/messages';
  import { LISTED, fresh, genreOf, genres, radioKey, type Spot } from './catalog';
  import { appRadio } from './listen.svelte';
  import StationRow from './StationRow.svelte';
  import type { Snippet } from 'svelte';
  import type { Station } from './catalog';

  /** The stations never heard of the place chosen, by genre. Their title is the total of the bar. */
  let { spot, actions: actionsOf }: { spot: Spot; actions?: Snippet<[Station, Station[]]> } =
    $props();

  const list = createQuery(() => ({
    queryKey: [
      ...radioKey,
      'fresh',
      spot.continent ?? null,
      spot.country ?? null,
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
  // A station played from here keeps its row, with its stop button, until the list loads again.
  const radio = appRadio();
  const unheard = (stations: Station[]) => stations.filter((s) => !radio.heard.has(s.id)).length;
  // A full answer is the top of a list that can be longer: its length counts nothing.
  const info = $derived.by(() => {
    const [count, top] = [unheard(shown), unheard(all)];
    if (all.length < LISTED) return m.radio_never_heard({ count });
    if (!genre) return m.radio_never_heard_top({ count: top });
    return m.radio_never_heard_top_genre({ count, top });
  });
</script>

<section class="fresh" aria-labelledby="radio-total">
  {#if all.length}
    <div class="head">
      <p>{info}</p>
      <div class="chips" role="group" aria-label={m.radio_genres()}>
        <Chip pressed={genre === null} onclick={() => (genre = null)}>{m.radio_genre_all()}</Chip>
        {#each genres(all) as g (g)}
          <Chip pressed={genre === g} onclick={() => (genre = g)}>{g}</Chip>
        {/each}
      </div>
    </div>
    <ul>
      {#each shown as station (station.id)}
        <li>
          <StationRow {station}>
            {#snippet actions()}{@render actionsOf?.(station, shown)}{/snippet}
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
    border-top: 1px solid var(--white-08);
    padding: var(--space-4) var(--space-5) var(--space-5);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3) var(--space-4);
    margin-bottom: var(--space-3);
  }

  p {
    margin: 0;
    color: var(--text-2);
    font-size: var(--font-size-base);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(420px, 100%), 1fr));
    gap: var(--space-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .empty {
    color: var(--text-muted);
  }
</style>
