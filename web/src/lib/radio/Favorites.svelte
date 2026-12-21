<script lang="ts">
  import Button from '../components/Button.svelte';
  import { m } from '../paraglide/messages';
  import { placeName } from './catalog';
  import { appRadio } from './listen.svelte';
  import ManageDialog from './ManageDialog.svelte';
  import { favoritesQuery } from './mine';
  import StationArt from './StationArt.svelte';

  /** "Le tue preferite": a card for each favorite, in the user's order, and "Gestisci". */
  const radio = appRadio();
  const favorites = favoritesQuery();
</script>

<section class="favorites" aria-labelledby="radio-favorites">
  <div class="head">
    <h2 id="radio-favorites">{m.radio_favorites_title()}</h2>
    <ManageDialog />
  </div>
  {#if favorites.data?.length}
    <ul aria-labelledby="radio-favorites">
      {#each favorites.data as station (station.id)}
        {@const on = radio.playing(station.id)}
        <li class="card">
          <StationArt id={station.id} size={56} />
          <div class="text">
            <span class="name" title={station.name}>{station.name}</span>
            <span class="place">{placeName(station) || m.radio_personal()}</span>
          </div>
          <Button
            variant="icon"
            class={on ? 'play on' : 'play'}
            icon={on ? 'pause' : 'play'}
            label={on
              ? m.radio_stop({ name: station.name })
              : m.radio_listen({ name: station.name })}
            onclick={() => radio.toggle(station, favorites.data)}
          />
        </li>
      {/each}
    </ul>
  {:else if favorites.isSuccess}
    <p class="empty">{m.radio_favorites_empty()}</p>
  {/if}
</section>

<style>
  .favorites {
    margin-bottom: var(--space-10);
  }

  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-4);
    margin-bottom: var(--space-4);
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-h3);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(320px, 100%), 1fr));
    gap: var(--space-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .card {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3);
    border: 1px solid var(--white-08);
    border-radius: var(--radius-xl);
    background: var(--white-04);
  }

  .text {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  .name,
  .place {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name {
    font-weight: 600;
  }

  /* A round play button with its icon only, filled with the accent while the station plays:
     the name keeps the rest of the card. */
  .card :global(.play) {
    flex: none;
    background: var(--white-12);
    color: var(--text-strong);
  }

  .card :global(.play.on) {
    background: var(--accent);
    color: var(--on-accent);
  }

  .place,
  .empty {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
</style>
