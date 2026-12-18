<script lang="ts">
  import { afterNavigate } from '$app/navigation';
  import { cover } from '../../audiobooks/format';
  import Cover from '../../components/Cover.svelte';
  import BookPanel from './BookPanel.svelte';
  import { appBook } from '../../audiobooks/player.svelte';
  import { tick } from 'svelte';
  import Icon from '../../components/Icon.svelte';
  import { m } from '../../paraglide/messages';
  import { songOf, type Station } from '../../radio/catalog';
  import { appRadio } from '../../radio/listen.svelte';
  import StationArt from '../../radio/StationArt.svelte';
  import { appPlayer } from '../app';
  import { artistsOf, coverOf } from '../now';
  import Panel from './Panel.svelte';
  import RadioPanel from './RadioPanel.svelte';
  import Vinyl from './Vinyl.svelte';

  /**
   * The player "island" of the top bar: compact, the record, "brano · artista",
   * the state, Play/Pause and the progress; "Apri il player" opens the full player over it. Hidden
   * while the queue is empty. A station on air takes its place: "In diretta", its logo,
   * the track on air, no progress; previous and next go round the favorites, and its own full player
   * opens in the same place.
   */
  const book = appBook();
  const player = appPlayer();
  const engine = player.engine;
  const track = $derived(player.queue.current);
  const artist = $derived(track ? artistsOf(track) : '');
  const radio = appRadio();
  const station = $derived(radio.live(!!track));
  const song = $derived(radio.title ? songOf(radio.title) : null);
  const percent = $derived(engine.duration > 0 ? (engine.position / engine.duration) * 100 : 0);

  let showBook = $state(false);
  let open = $state(false);
  let wrap: HTMLElement | undefined = $state();
  let opener: HTMLButtonElement | undefined = $state();

  afterNavigate(() => (showBook = open = radio.expanded = false));
  $effect(() => {
    if (station || book.detail) open = false;
    if (!book.detail) showBook = false;
  });

  /** Closes the full player; `focus` gives the focus back to the island (Escape, "Riduci il player"). */
  async function close(focus: boolean) {
    showBook = open = radio.expanded = false;
    if (!focus) return;
    await tick();
    opener?.focus();
  }

  // A click outside closes the full player, as a popover does.
  function outside(event: PointerEvent) {
    if ((showBook || open || radio.expanded) && wrap && !wrap.contains(event.target as Node))
      void close(false);
  }

  /** It holds the text of the island in its order, as who speaks to the browser reads it (WCAG 2.5.3). */
  function stationLabel({ name }: Station): string {
    const state = radio.on ? m.radio_live() : m.radio_stopped();
    if (!song) return m.radio_open({ state, name });
    return song.artist
      ? m.radio_open_song({ state, track: song.track, name, artist: song.artist })
      : m.radio_open_title({ state, title: song.track, name });
  }
</script>

<svelte:document onpointerdown={outside} />

{#if book.detail || station || track}
  <div class="wrap" bind:this={wrap}>
    {#if book.detail}
      {@const current = book.detail.book}
      {@const label = m.book_player_short({ n: (book.chapter?.idx ?? 0) + 1 })}
      <div class="island">
        <button
          bind:this={opener}
          type="button"
          class="open"
          aria-label={m.player_open_track({ title: label + ' · ' + current.title })}
          aria-expanded={showBook}
          aria-controls="player-panel"
          onclick={() => (showBook = !showBook)}
        >
          <div class="mini"><Cover src={cover(current, 64)} seed={current.title} /></div>
          <span class="text"><strong>{label}</strong> · {current.title}</span>
          <span class="eq" class:paused={!book.playing} aria-hidden="true">
            <span></span><span></span><span></span>
          </span>
        </button>
        <button
          type="button"
          class="btn btn-icon toggle"
          aria-label={book.playing ? m.player_pause() : m.player_play()}
          aria-keyshortcuts="Space"
          onclick={() => book.toggle()}
        >
          <Icon name={book.playing ? 'pause' : 'play'} size={18} filled />
        </button>
        <span class="progress" aria-hidden="true">
          <span style:width="{(100 * book.position) / (current.duration_ms || 1)}%"></span>
        </span>
      </div>
    {:else if station}
      <div class="island">
        <button
          bind:this={opener}
          type="button"
          class="open now"
          aria-label={stationLabel(station)}
          aria-expanded={radio.expanded}
          aria-controls="player-panel"
          onclick={() => (radio.expanded = !radio.expanded)}
        >
          <StationArt id={station.id} size={32} />
          <span class="text">
            <span class="live" class:stopped={!radio.on}>
              {radio.on ? m.radio_live() : m.radio_stopped()}
            </span>
            <strong>{song?.track ?? station.name}</strong>{#if song}<span class="artist">
                · {station.name}
              </span>{/if}
          </span>
        </button>
        <button
          type="button"
          class="btn btn-icon toggle"
          aria-label={m.radio_previous()}
          onclick={() => radio.step(-1)}
        >
          <Icon name="previous" size={16} />
        </button>
        <button
          type="button"
          class="btn btn-icon toggle"
          aria-label={radio.on
            ? m.radio_stop({ name: station.name })
            : m.radio_listen({ name: station.name })}
          aria-keyshortcuts="Space"
          onclick={() => radio.toggle(station)}
        >
          <Icon name={radio.on ? 'stop' : 'play'} size={18} filled />
        </button>
        <button
          type="button"
          class="btn btn-icon toggle"
          aria-label={m.radio_next()}
          onclick={() => radio.step(1)}
        >
          <Icon name="next" size={16} />
        </button>
      </div>
    {:else if track}
      <div class="island">
        <button
          bind:this={opener}
          type="button"
          class="open"
          aria-label={artist
            ? m.player_open({ title: track.title, artist })
            : m.player_open_track({ title: track.title })}
          aria-expanded={open}
          aria-controls="player-panel"
          onclick={() => (open = !open)}
        >
          <Vinyl
            src={coverOf(track, 64)}
            seed={track.album ?? track.title}
            size={32}
            spinning={player.playing}
          />
          <span class="text">
            <strong>{track.title}</strong>{#if artist}<span class="artist"> · {artist}</span>{/if}
          </span>
          <span class="eq" class:paused={!player.playing} aria-hidden="true">
            <span></span><span></span><span></span>
          </span>
        </button>
        <button
          type="button"
          class="btn btn-icon toggle"
          aria-label={player.playing ? m.player_pause() : m.player_play()}
          aria-keyshortcuts="Space"
          onclick={() => player.toggle()}
        >
          <Icon name={player.playing ? 'pause' : 'play'} size={18} filled />
        </button>
        <span class="progress" aria-hidden="true"><span style:width="{percent}%"></span></span>
      </div>
    {/if}
    {#if showBook && book.detail}
      <BookPanel {player} onclose={() => close(true)} />
    {:else if radio.expanded && radio.station}
      <RadioPanel {player} station={radio.station} onclose={() => close(true)} />
    {:else if open && track}
      <Panel {player} {track} onclose={() => close(true)} />
    {/if}
  </div>
{/if}

<style>
  .mini {
    width: 32px;
    flex: none;
  }

  .wrap {
    position: relative;
    min-width: 0;
  }

  .island {
    position: relative;
    display: flex;
    align-items: center;
    box-sizing: border-box;
    /* As wide as the full player and framed in the accent: it opens downwards only (Panel.svelte). */
    width: 440px;
    max-width: 100%;
    height: var(--control-height);
    padding: 0 2px 0 0;
    border: 1.5px solid var(--accent);
    border-radius: var(--radius-full);
    background: var(--surface-island);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.6);
    overflow: hidden;
    transition: transform 0.2s ease;
  }

  .island:hover {
    transform: scale(1.03);
  }

  .open {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-width: 0;
    height: 100%;
    padding: 0 8px 0 5px;
    border: 0;
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }

  .text {
    min-width: 0;
    overflow: hidden;
    font-size: var(--font-size-md);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .artist {
    margin-left: 0.3em;
    color: var(--text-muted);
  }

  .now :global(.art) {
    border-radius: var(--radius-full);
  }

  .live {
    margin-right: 6px;
    padding: 1px 6px;
    border-radius: var(--radius-full);
    background: var(--accent);
    color: var(--on-accent);
    font-size: var(--font-size-xs);
    font-weight: 600;
    text-transform: uppercase;
  }

  .live.stopped {
    background: var(--surface-track);
    color: var(--text);
  }

  .eq {
    display: flex;
    flex: none;
    margin-left: auto;
    align-items: flex-end;
    gap: 2px;
    height: 14px;
  }

  .eq span {
    width: 3px;
    height: 14px;
    background: var(--accent);
    transform-origin: bottom;
    animation: eq 0.9s ease-in-out infinite;
  }

  .eq span:nth-child(2) {
    animation-delay: -0.3s;
  }

  .eq span:nth-child(3) {
    animation-delay: -0.6s;
  }

  .eq.paused span {
    animation-play-state: paused;
  }

  .toggle {
    flex: none;
    width: 38px;
    min-height: 38px;
    color: var(--text);
  }

  .progress {
    position: absolute;
    right: 20px;
    bottom: 0;
    left: 20px;
    height: 2px;
    background: var(--white-12);
  }

  .progress span {
    display: block;
    height: 100%;
    background: var(--accent);
  }

  @keyframes eq {
    0%,
    100% {
      transform: scaleY(0.3);
    }

    50% {
      transform: scaleY(1);
    }
  }

  /* On a phone the top bar gives the island the width of its content: the record and Play/Pause. */
  @media (max-width: 600px) {
    .island {
      width: auto;
    }

    .text,
    .eq {
      display: none;
    }
  }
</style>
