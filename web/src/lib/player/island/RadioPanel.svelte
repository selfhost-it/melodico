<script lang="ts">
  import { resolve } from '$app/paths';
  import Icon from '../../components/Icon.svelte';
  import { formatDuration } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import { formatOf, genreOf, songOf, whereOf, type Station } from '../../radio/catalog';
  import { appRadio } from '../../radio/listen.svelte';
  import StationArt from '../../radio/StationArt.svelte';
  import StationHeart from '../../radio/StationHeart.svelte';
  import type { Player } from '../player.svelte';
  import PanelFrame from './PanelFrame.svelte';
  import Volume from './Volume.svelte';

  /**
   * The full player of a station, in the frame of the music's: its logo, the song on air, how long it
   * has played (a live stream has no seek), the controls, the volume and where the station is.
   */
  let { player, station, onclose }: { player: Player; station: Station; onclose: () => void } =
    $props();

  const radio = appRadio();
  const song = $derived(radio.title ? songOf(radio.title) : null);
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
    const timer = setInterval(() => (now = Date.now()), 10_000);
    return () => clearInterval(timer);
  });
  const listening = $derived.by(() => {
    if (!radio.on) return m.radio_stream_stopped();
    if (radio.since === null) return m.player_loading();
    const minutes = Math.floor((now - radio.since) / 60_000);
    return minutes > 0
      ? m.radio_listening({ duration: formatDuration(minutes * 60) })
      : m.radio_listening_now();
  });
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- the map is resolved, with its query; the site is the station's -->
<PanelFrame label={m.radio_player()} title={song?.track ?? station.name} {onclose}>
  {#snippet art()}
    <div class="art"><StationArt id={station.id} size={112} /></div>
  {/snippet}
  {#snippet status()}
    {#if radio.on}<span class="dot" aria-hidden="true"></span>{m.radio_live()}
    {:else}{m.radio_stopped()}{/if}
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
    <span class="bar" class:on={radio.on} aria-hidden="true"><span></span></span>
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
      aria-label={radio.on
        ? m.radio_stop({ name: station.name })
        : m.radio_listen({ name: station.name })}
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
          class="btn btn-icon"
          href={site}
          target="_blank"
          rel="noopener noreferrer"
          aria-label={m.radio_site({ name: station.name })}
        >
          <Icon name="external" size={18} />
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

  .dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 8px;
    border-radius: 50%;
    background: #f26b5b;
    animation: pulse 1.8s ease-in-out infinite;
  }

  p {
    margin: 0;
  }

  .artist {
    margin-top: 4px;
    overflow: hidden;
    color: var(--text-3);
    font-size: var(--font-size-md);
    font-weight: 600;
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
    height: 30px;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
  }

  .bar {
    flex: 1;
    height: 4px;
    overflow: hidden;
    border-radius: var(--radius-xs);
    background: var(--white-12);
  }

  .bar span {
    display: block;
    width: calc(100% + 22px);
    height: 100%;
    background: repeating-linear-gradient(90deg, var(--accent) 0 11px, transparent 11px 22px);
    opacity: 0.3;
  }

  .bar.on span {
    opacity: 1;
    animation: flow 1.2s linear infinite;
  }

  .tag {
    color: var(--text-3);
    font-weight: 600;
    letter-spacing: 0.12em;
    text-transform: uppercase;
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
    border-top: 1px solid var(--white-12);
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
    grid-template-columns: auto minmax(0, 1fr);
    gap: 8px 16px;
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

  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }

  @keyframes flow {
    from {
      transform: translateX(-22px);
    }
  }
</style>
