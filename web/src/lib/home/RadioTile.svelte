<script lang="ts">
  import { resolve } from '$app/paths';
  import type { components } from '../api/schema';
  import { m } from '../paraglide/messages';
  import { genreOf, placeName } from '../radio/catalog';
  import { appRadio } from '../radio/listen.svelte';
  import StationArt from '../radio/StationArt.svelte';
  import RoundPlay from './RoundPlay.svelte';
  import Tile from './Tile.svelte';

  type Listen = components['schemas']['RadioListen'];

  /** "Ultima radio · In diretta": the station heard last, with "Ascolta". */
  let { station }: { station?: Listen | null } = $props();
  const radio = appRadio();
  const details = $derived(
    station ? [placeName(station), genreOf(station)].filter(Boolean).join(' · ') : ''
  );
</script>

<Tile
  label={m.home_radio()}
  span={5}
  glow={station ? 'linear-gradient(#0b3954, #0b3954)' : undefined}
>
  {#snippet aside()}
    {#if station}<span class="live"><span class="dot"></span>{m.radio_live()}</span>{/if}
  {/snippet}
  {#if station}
    <div class="row">
      <span class="art"><StationArt id={station.id} size={132} /></span>
      <div class="text">
        <h3><a href={resolve('/(app)/radio')}>{station.name}</a></h3>
        {#if details}<p>{details}</p>{/if}
      </div>
      <RoundPlay
        label={radio.playing(station.id)
          ? m.radio_stop({ name: station.name })
          : m.radio_listen({ name: station.name })}
        icon={radio.playing(station.id) ? 'pause' : 'play'}
        onclick={() => radio.toggle(station)}
      />
    </div>
  {:else}
    <p class="empty">{m.home_radio_empty()}</p>
    <a class="explore" href={resolve('/(app)/radio')}>{m.home_radio_explore()}</a>
  {/if}
</Tile>

<style>
  .live {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--font-size-xs);
    font-weight: 600;
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #f26b5b;
    animation: pulse 1.8s ease-in-out infinite;
  }

  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }

  .row {
    display: flex;
    align-items: flex-end;
    gap: 20px;
    margin-top: auto;
  }

  .art :global(img) {
    display: block;
    border-radius: var(--radius-2xl);
    box-shadow: var(--shadow-cover);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  h3 {
    margin: 0;
    font-size: var(--font-size-h3);
    line-height: 1;
    overflow-wrap: anywhere;
  }

  h3 a:hover {
    text-decoration: underline;
  }

  p {
    margin: 0;
    color: var(--text-2);
    font-size: var(--font-size-md);
  }

  .empty {
    color: var(--text-muted);
    font-size: var(--font-size-base);
  }

  .explore {
    display: flex;
    align-items: center;
    align-self: flex-start;
    min-height: 44px;
    font-weight: 600;
  }

  .explore:hover {
    text-decoration: underline;
  }

  /* The tile is narrower than 400 px, its padding included. */
  @container tile (max-width: 350px) {
    .art :global(img) {
      width: 96px;
      height: 96px;
    }
  }
</style>
