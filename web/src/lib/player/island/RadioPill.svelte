<script lang="ts">
  import { m } from '../../paraglide/messages';
  import { placeName, songOf, type Station } from '../../radio/catalog';
  import { appRadio } from '../../radio/listen.svelte';
  import StationArt from '../../radio/StationArt.svelte';
  import Pill from './Pill.svelte';
  import RadioDot from './RadioDot.svelte';

  let {
    station,
    expanded,
    onopen,
    opener = $bindable()
  }: {
    station: Station;
    expanded: boolean;
    onopen: () => void;
    opener?: HTMLButtonElement;
  } = $props();

  const radio = appRadio();
  const song = $derived(radio.displayTitle ? songOf(radio.displayTitle) : null);
  const title = $derived(song?.track ?? station.name);
  const secondary = $derived(song ? station.name : placeName(station));
  const status = $derived(radio.on ? m.radio_live_stream() : m.radio_stopped());
  const label = $derived([title, secondary, status].filter(Boolean).join(', '));
</script>

<Pill
  bind:opener
  {expanded}
  {onopen}
  padding="0 10px 0 6px"
  label={m.player_open_track({ title: label })}
  progress={null}
  actionLabel={radio.on ? m.radio_pill_stop() : m.radio_pill_listen()}
  actionIcon={radio.on ? 'stop' : 'play'}
  onaction={() => radio.toggle(station)}
>
  {#snippet art()}<StationArt id={station.id} size={32} />{/snippet}
  {#snippet text()}<strong>{title}</strong>{secondary ? ' · ' + secondary : ''}{/snippet}
  {#snippet end()}
    <span class="live"><RadioDot on={radio.on} />{status}</span>
  {/snippet}
</Pill>

<style>
  .live {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-3);
  }
</style>
