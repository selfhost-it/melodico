<script lang="ts">
  import { resolve } from '$app/paths';
  import { createQuery } from '@tanstack/svelte-query';
  import { api, keys } from '../../api';
  import Cover from '../../components/Cover.svelte';
  import Slider from '../../components/Slider.svelte';
  import { formatClock } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import { prefsQuery } from '../../shell/session';
  import { coverOf, formatQuality } from '../now';
  import type { Player } from '../player.svelte';
  import type { QueueTrack } from '../queue.svelte';
  import Controls from './Controls.svelte';
  import PanelFrame from './PanelFrame.svelte';
  import UpNext from './UpNext.svelte';
  import { panelTint } from './tint';
  import Vinyl from './Vinyl.svelte';

  /**
   * The full player of the island: the cover with its record, the track, the
   * progress, the controls, the volume and "Prossimi". There is no lyrics view: "Testo" stays hidden.
   */
  let {
    phase,
    player,
    track,
    onclose
  }: { phase: 'in' | 'out'; player: Player; track: QueueTrack; onclose: () => void } = $props();

  const engine = $derived(player.engine);
  const facts = $derived([formatQuality(track.quality), track.year].filter(Boolean).join(' · '));
  const progress = $derived(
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
  const ambient = $derived(ambientOn ? panelTint(album.data?.ambient_color) : undefined);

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
</script>

<PanelFrame {phase} label={m.player_label()} title={track.title} {ambient} {onclose}>
  {#snippet art()}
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
  {/snippet}
  {#snippet status()}{progress}{/snippet}
  {#snippet details()}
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
    {#if facts}<p class="details num">{facts}</p>{/if}
  {/snippet}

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
</PanelFrame>

<style>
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

  p {
    margin: 0;
  }

  /* One line that clips its overflow: 4 px of padding, taken back by the margins, keep the focus
     ring of the links (2 px wide, 2 px away) inside the clip. */
  .links {
    margin: 0 -4px -4px;
    padding: 4px;
    overflow: hidden;
    color: var(--text-3);
    font-size: var(--font-size-md);
    text-overflow: ellipsis;
    white-space: nowrap;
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
    background: rgba(255, 255, 255, 0.22);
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
  }
</style>
