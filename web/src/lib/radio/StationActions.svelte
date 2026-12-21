<script lang="ts">
  import Button from '../components/Button.svelte';
  import { m } from '../paraglide/messages';
  import type { Station } from './catalog';
  import { appRadio } from './listen.svelte';
  import StationHeart from './StationHeart.svelte';

  /** The favorite heart and "Ascolta" / "Ferma" of a station. */
  let { station, list }: { station: Station; list?: Station[] } = $props();
  const radio = appRadio();
  const on = $derived(radio.playing(station.id));
</script>

<StationHeart {station} />
<Button
  variant="icon"
  icon={on ? 'pause' : 'play'}
  label={on ? m.radio_stop({ name: station.name }) : m.radio_listen({ name: station.name })}
  onclick={() => radio.toggle(station, list)}
/>
