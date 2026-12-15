<script lang="ts">
  import { resolve } from '$app/paths';
  import { createQuery } from '@tanstack/svelte-query';
  import { onMount } from 'svelte';
  import { api, keys } from '../../api';
  import Cover from '../../components/Cover.svelte';
  import Icon from '../../components/Icon.svelte';
  import Slider from '../../components/Slider.svelte';
  import { formatClock } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import { prefsQuery } from '../../shell/session';
  import { coverOf, formatQuality } from '../now';
  import type { Player } from '../player.svelte';
  import type { QueueTrack } from '../queue.svelte';
  import Controls from './Controls.svelte';
  import UpNext from './UpNext.svelte';
  import Vinyl from './Vinyl.svelte';

  /**
   * The full player of the island: the cover with its record, the track, the
   * progress, the controls, the volume and "Prossimi". There is no lyrics view: "Testo" stays hidden.
   */
  let { player, track, onclose }: { player: Player; track: QueueTrack; onclose: () => void } =
    $props();

  const engine = $derived(player.engine);
  const details = $derived([formatQuality(track.quality), track.year].filter(Boolean).join(' · '));
  const status = $derived(
    engine.state === 'loading' || engine.state === 'buffering'
      ? m.player_loading()
      : player.playing
        ? m.player_playing()
        : m.player_paused()
  );

  // The "ambient" background: the color of the album, if the user keeps it on (Profilo, Preferenze).
  const prefs = prefsQuery();
  const ambientOn = $derived(prefs.data?.ambient ?? false);
  const album = createQuery(() => ({
    queryKey: [...keys.albums, track.album_id],
    queryFn: async () =>
      (await api.GET('/api/albums/{id}', { params: { path: { id: track.album_id! } } })).data,
    enabled: ambientOn && track.album_id !== undefined
  }));
  const ambient = $derived(ambientOn ? album.data?.ambient_color : undefined);

  // While the progress is dragged it stays where the pointer is; letting go seeks there.
  let held: number | null = $state(null);
  // The 56 bars of the progress, in the accent up to the position.
  const BARS = Array.from(
    { length: 56 },
    (_, i) => 6 + Math.round(Math.abs(Math.sin(i * 0.7) * Math.cos(i * 0.23)) * 22 + (i % 3) * 2)
  );
  const played = $derived((BARS.length * (held ?? engine.position)) / Math.max(engine.duration, 1));
  const at = (seconds: number) =>
    m.player_position({ position: formatClock(seconds), duration: formatClock(engine.duration) });

  let reduce: HTMLButtonElement | undefined = $state();
  onMount(() => reduce?.focus());
</script>

<!-- Escape anywhere in the full player closes it, as in a popover. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  id="player-panel"
  class="panel"
  class:ambient
  style:--ambient={ambient}
  aria-label={m.player_label()}
  onkeydown={(event) => {
    if (event.key === 'Escape') onclose();
  }}
>
  <div class="head">
    <div class="art">
      <span class="record">
        <Vinyl
          src={coverOf(track, 256)}
          seed={track.album ?? track.title}
          size={104}
          label={0.42}
          spinning={player.playing}
        />
      </span>
      <div class="cover"><Cover src={coverOf(track, 256)} seed={track.album ?? track.title} /></div>
    </div>
    <div class="meta">
      <p class="status">{status}</p>
      <p class="title">{track.title}</p>
      <p class="links">
        {#each track.artists ?? [] as artist, i (artist.id)}
          {#if i > 0}<span>, </span>{/if}
          <a href={resolve('/(app)/artists/[id]', { id: String(artist.id) })}>{artist.name}</a>
        {/each}
        {#if track.album_id && track.album}
          {#if track.artists?.length}<span> · </span>{/if}
          <a href={resolve('/(app)/albums/[id]', { id: String(track.album_id) })}>{track.album}</a>
        {/if}
      </p>
      {#if details}<p class="details num">{details}</p>{/if}
    </div>
    <button
      bind:this={reduce}
      type="button"
      class="btn btn-icon reduce"
      aria-label={m.player_close()}
      aria-expanded="true"
      aria-controls="player-panel"
      onclick={onclose}
    >
      <Icon name="chevron-up" size={18} />
    </button>
  </div>

  <div class="time num">
    <span>{formatClock(held ?? engine.position)}</span>
    <!-- The pointer only holds the position while dragging; the keys go to the slider. -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="seek"
      onpointerdown={() => (held = engine.position)}
      onpointercancel={() => (held = null)}
    >
      <!-- The bars draw the progress; the slider over them, unseen but for its focus, takes it. -->
      <div class="bars" aria-hidden="true">
        {#each BARS as height, i (i)}
          <span class:played={i < played} style:height="{height}px"></span>
        {/each}
      </div>
      <Slider
        value={held ?? engine.position}
        max={Math.max(engine.duration, 1)}
        label={m.player_progress()}
        valueText={at}
        onchange={(seconds) => {
          held = null;
          player.seek(seconds);
        }}
      />
    </div>
    <span>{formatClock(engine.duration)}</span>
  </div>

  <Controls {player} />

  <UpNext {player} />
</section>

<style>
  /* Fixed where the island sits at the top of the page (TopBar.svelte): the page scrolls under it. */
  .panel {
    position: fixed;
    z-index: 30;
    top: 20px;
    right: 40px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    box-sizing: border-box;
    width: min(440px, calc(100vw - 32px));
    max-height: calc(100dvh - 40px);
    overflow-y: auto;
    padding: 18px;
    border: 1px solid var(--white-16);
    border-radius: var(--radius-island);
    background: var(--surface-island);
    box-shadow: var(--shadow-island);
    transform-origin: top right;
    animation: drop 0.45s cubic-bezier(0.2, 0.8, 0.2, 1) both;
  }

  /* Half the ambient color: the muted text keeps its WCAG AA contrast on it. */
  .ambient {
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--ambient) 50%, #000) 0%,
      var(--surface-island) 75%
    );
  }

  .head {
    display: flex;
    align-items: flex-start;
    gap: 16px;
  }

  .art {
    position: relative;
    flex: none;
    width: 140px;
    height: 112px;
  }

  .record {
    position: absolute;
    top: 4px;
    left: 36px;
  }

  .cover {
    position: relative;
    width: 112px;
  }

  .meta {
    flex: 1;
    min-width: 0;
    padding-top: 2px;
  }

  p {
    margin: 0;
  }

  .status {
    color: var(--text-3);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  .title {
    margin-top: 6px;
    font-family: var(--font-display);
    font-size: 26px;
    font-weight: 700;
    line-height: 1.05;
    letter-spacing: -0.02em;
    overflow-wrap: anywhere;
  }

  .links {
    margin-top: 4px;
    color: var(--text-3);
    font-size: var(--font-size-md);
  }

  .links a {
    color: inherit;
  }

  .links a:first-child {
    font-weight: 600;
  }

  .details {
    margin-top: 6px;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
  }

  .reduce {
    flex: none;
    margin: -8px -8px 0 0;
  }

  .time {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
  }

  .seek {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 30px;
  }

  .bars {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    gap: 2px;
    overflow: hidden;
  }

  .bars span {
    flex: 1 1 0;
    min-width: 2px;
    border-radius: 1px;
    background: var(--surface-track);
  }

  .bars .played {
    background: var(--accent);
  }

  .seek :global(.slider) {
    position: relative;
    height: 100%;
  }

  .seek :global(.slider-track),
  .seek :global(.slider-range) {
    background: transparent;
  }

  .seek :global(.slider-thumb:not(:focus-visible)) {
    opacity: 0;
  }

  /* The padding of the top bar on a narrow screen. */
  @media (max-width: 800px) {
    .panel {
      right: 16px;
    }
  }

  /* On a phone a smaller cover leaves the title its room: it breaks between words, not inside one. */
  @media (max-width: 600px) {
    .art {
      width: 80px;
      height: 80px;
    }

    .record {
      display: none;
    }

    .cover {
      width: 80px;
    }

    .title {
      font-size: 22px;
    }
  }

  @keyframes drop {
    from {
      border-radius: 40px;
      opacity: 0.4;
      transform: scale(0.4, 0.15);
    }

    to {
      opacity: 1;
      transform: none;
    }
  }
</style>
