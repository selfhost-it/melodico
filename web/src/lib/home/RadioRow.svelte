<script lang="ts">
  import { resolve } from '$app/paths';
  import type { components } from '../api/schema';
  import { m } from '../paraglide/messages';
  import { genreOf, placeName } from '../radio/catalog';
  import { appRadio } from '../radio/listen.svelte';
  import StationArt from '../radio/StationArt.svelte';
  import RowCard from './RowCard.svelte';

  let { station }: { station: components['schemas']['RadioListen'] } = $props();
  const radio = appRadio();
  const playing = $derived(radio.playing(station.id));
</script>

<RowCard
  label={m.home_radio()}
  title={station.name}
  href={resolve('/(app)/radio')}
  details={[placeName(station), genreOf(station)].filter(Boolean).join(' · ')}
  blend="70%"
  {playing}
  onclick={() => radio.toggle(station)}
  playLabel={playing
    ? m.radio_stop({ name: station.name })
    : m.radio_listen({ name: station.name })}
>
  {#snippet art()}<StationArt id={station.id} size={72} />{/snippet}
  {#snippet aside()}<span class="live"><span class="dot"></span>{m.radio_live()}</span>{/snippet}
</RowCard>

<style>
  .live {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--font-size-xs);
    font-weight: 600;
  }

  .dot {
    flex: none;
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
</style>
