<script lang="ts">
  import { resolve } from '$app/paths';
  import Icon from '../../components/Icon.svelte';
  import { formatDuration } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import { formatOf, genreOf, logoOf, songOf, whereOf, type Station } from '../../radio/catalog';
  import { appRadio } from '../../radio/listen.svelte';
  import StationArt from '../../radio/StationArt.svelte';
  import StationHeart from '../../radio/StationHeart.svelte';
  import type { Player } from '../player.svelte';
  import PanelFrame from './PanelFrame.svelte';
  import RadioDot from './RadioDot.svelte';
  import Volume from './Volume.svelte';

  /**
   * The full player of a station, in the frame of the music's: its logo, the song on air, how long it
   * has played (a live stream has no seek), the controls, the volume and where the station is.
   */
  let {
    phase,
    player,
    station,
    onclose
  }: { phase: 'in' | 'out'; player: Player; station: Station; onclose: () => void } = $props();

  const radio = appRadio();
  const song = $derived(radio.displayTitle ? songOf(radio.displayTitle) : null);
  const site = $derived(/^https?:\/\//i.test(station.homepage) ? station.homepage : '');
  const onMap = $derived(
    station.countrycode &&
      `${resolve('/(app)/radio')}?${new URLSearchParams({
        country: station.countrycode,
        place: station.place ?? ''
      })}`
  );
  const facts = $derived(
    [
      [m.radio_where(), whereOf(station)],
      [m.radio_genre(), genreOf(station)],
      [m.radio_format(), formatOf(station)]
    ].filter(([, value]) => value)
  );

  let now = $state(Date.now());
  $effect(() => {
    if (radio.since === null) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 10_000);
    return () => clearInterval(timer);
  });
  const listening = $derived.by(() => {
    const elapsed = radio.since === null ? radio.stoppedDuration : now - radio.since;
    if (elapsed === null) return radio.on ? m.player_loading() : m.radio_stream_stopped();
    const minutes = Math.floor(elapsed / 60_000);
    return minutes > 0
      ? m.radio_listening({ duration: formatDuration(minutes * 60) })
      : m.radio_listening_now();
  });
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- the map is resolved, with its query; the site is the station's -->
<PanelFrame
  {phase}
  label={m.player_label()}
  image={logoOf(station.id)}
  title={song?.track ?? station.name}
  {onclose}
>
  {#snippet art()}
    <div class="art"><StationArt id={station.id} size={112} /></div>
  {/snippet}
  {#snippet status()}
    <span class="status">
      <RadioDot on={radio.on} />{radio.on ? m.radio_live() : m.radio_stopped()}
    </span>
  {/snippet}
  {#snippet details()}
    {#if song}
      {#if song.artist}<p class="artist">{song.artist}</p>{/if}
      <p class="note">{m.radio_on_station()} <strong>{station.name}</strong></p>
    {:else}
      <p class="note">{radio.on ? m.radio_no_title() : m.radio_stopped_note()}</p>
    {/if}
  {/snippet}

  <div class="live num">
    <span>{listening}</span>
    <span class="bar" class:on={radio.on} aria-hidden="true"></span>
    <span class="tag">{m.radio_live_stream()}</span>
  </div>

  <div class="controls">
    <span class="side"><StationHeart {station} /></span>
    <button
      type="button"
      class="btn btn-icon strong"
      aria-label={m.radio_previous()}
      aria-keyshortcuts="Shift+ArrowLeft"
      onclick={() => radio.step(-1)}
    >
      <Icon name="previous" />
    </button>
    <button
      type="button"
      class="btn btn-primary btn-icon play"
      aria-label={radio.on ? m.radio_pill_stop() : m.radio_pill_listen()}
      aria-keyshortcuts="Space"
      onclick={() => radio.toggle(station)}
    >
      <Icon name={radio.on ? 'stop' : 'play'} size={22} />
    </button>
    <button
      type="button"
      class="btn btn-icon strong"
      aria-label={m.radio_next()}
      aria-keyshortcuts="Shift+ArrowRight"
      onclick={() => radio.step(1)}
    >
      <Icon name="next" />
    </button>
    <span class="side">
      {#if onMap}
        <a
          class="btn btn-icon"
          href={onMap}
          aria-label={m.radio_show_on_map({ name: station.name })}
        >
          <Icon name="pin" size={18} />
        </a>
      {/if}
    </span>
  </div>

  <Volume {player}>
    {#snippet children(percent)}
      <span class="percent num" aria-hidden="true">{percent}</span>
      {#if site}
        <a
          class="btn btn-icon site"
          href={site}
          target="_blank"
          rel="noopener noreferrer"
          aria-label={m.radio_site({ name: station.name })}
        >
          <Icon name="external" size={16} />
        </a>
      {/if}
    {/snippet}
  </Volume>

  {#if facts.length}
    <div class="station">
      <h2>{m.radio_station()}</h2>
      <dl>
        {#each facts as [name, value] (name)}
          <dt>{name}</dt>
          <dd>{value}</dd>
        {/each}
      </dl>
    </div>
  {/if}
</PanelFrame>

<style>
  /* The place and the size of the cover of an album (Panel.svelte). */
  .art {
    flex: none;
    width: 112px;
    height: 112px;
  }

  .art :global(img) {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: var(--radius-2xl);
    box-shadow: var(--shadow-cover);
  }

  .status {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  p {
    margin: 0;
  }

  .artist {
    margin-top: 4px;
    overflow: hidden;
    color: var(--text-3);
    font-size: var(--font-size-md);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .note {
    margin-top: 6px;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }

  .note strong {
    color: var(--text-2);
  }

  .live {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
  }

  .bar {
    flex: 1;
    height: 3px;
    background: repeating-linear-gradient(90deg, var(--accent) 0 10px, transparent 10px 18px);
    opacity: 0.3;
  }

  .bar.on {
    opacity: 1;
  }

  .tag {
    color: var(--text-2);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  .site {
    width: 36px;
    min-height: 36px;
  }

  .controls {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  /* The heart and the map keep their place, also for who has none. */
  .side {
    display: flex;
    width: var(--control-height);
  }

  .strong {
    color: var(--text);
  }

  .play {
    width: 56px;
    min-height: 56px;
    color: var(--on-accent);
  }

  .percent {
    flex: none;
    width: 36px;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    text-align: right;
  }

  .station {
    padding-top: 12px;
    border-top: 1px solid var(--white-08);
  }

  h2 {
    margin: 0 0 8px;
    color: var(--text-3);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  dl {
    display: grid;
    grid-template-columns: 64px minmax(0, 1fr);
    gap: 10px 16px;
    margin: 0;
    font-size: var(--font-size-md);
    line-height: 1.35;
  }

  dt {
    color: var(--text-muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  @media (max-width: 600px) {
    .art {
      width: 80px;
      height: 80px;
    }
  }
</style>
