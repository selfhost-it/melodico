<script lang="ts">
  import { resolve } from '$app/paths';
  import { createQuery } from '@tanstack/svelte-query';
  import { tick, untrack } from 'svelte';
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
  import type { LyricImports } from './lyrics-query.svelte';
  import PanelFrame from './PanelFrame.svelte';
  import SongTabs from './SongTabs.svelte';
  import { panelTint } from './tint';
  import Vinyl from './Vinyl.svelte';

  /**
   * The full player of the island: the cover with its record, the track, the
   * progress, the controls, the volume and the queue or lyrics.
   */
  let {
    phase,
    player,
    track,
    lyrics,
    onclose
  }: {
    phase: 'in' | 'out';
    player: Player;
    track: QueueTrack;
    lyrics: LyricImports;
    onclose: () => void;
  } = $props();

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

  // The request runs only with the panel open. A server may finish and cache it
  // after the panel closes, so a failed read need not automatically start over.
  const wave = createQuery(() => {
    const id = track.id;
    return {
      queryKey: [...keys.library, 'waveform', id],
      queryFn: async ({ signal }) => {
        const { data } = await api.GET('/api/tracks/{id}/waveform', {
          signal,
          params: { path: { id } }
        });
        return data?.bars ?? null;
      },
      retry: false,
      refetchOnWindowFocus: false
    };
  });
  // A scan can replace the file under the same id. Ignore the previous data
  // during a refetch, including when that fetch is paused or has failed.
  const levels = $derived(wave.isSuccess && wave.fetchStatus === 'idle' ? wave.data : null);
  const bars = $derived(Array.from({ length: 56 }, (_, i) => 4 + 0.26 * (levels?.[i] ?? 0)));
  let held = $state<number | null>(null);
  // A key commits synchronously inside keydown. During a drag it adjusts the
  // preview, but only the pointer release should finish the gesture.
  let keydown = false;
  let seek: HTMLDivElement | undefined = $state();
  let sliderKey = $state(0);
  const trackId = $derived(track.id);
  $effect.pre(() => {
    void trackId;
    untrack(cancelDrag);
  });
  function cancelDrag() {
    if (held === null) return;
    // The slider listens on the document until pointerup. Discard its active
    // gesture too, so a late move and release cannot seek another track.
    const focused = seek?.contains(document.activeElement);
    held = null;
    sliderKey++;
    if (focused)
      void tick().then(() =>
        seek?.querySelector<HTMLElement>('[role="slider"]')?.focus({ preventScroll: true })
      );
  }
  // The slider also writes back when it snaps fractional playback ticks to its
  // step. Keep those writes and keyboard input local until a pointer starts a drag.
  let slider = $derived(held ?? engine.position);
  function drag(event: PointerEvent) {
    if (event.button === 0 && event.target instanceof Element && event.target.closest('.slider'))
      held = slider;
  }
  function preview(value: number) {
    if (held !== null) held = value;
    else slider = value;
  }
  const played = $derived((bars.length * (held ?? engine.position)) / Math.max(engine.duration, 1));
  const at = (seconds: number) =>
    m.player_position({ position: formatClock(seconds), duration: formatClock(engine.duration) });
</script>

<PanelFrame
  {phase}
  showLyrics={lyrics.view.tab === 'lyrics'}
  label={m.player_label()}
  title={track.title}
  {ambient}
  {onclose}
>
  {#snippet art()}
    {#snippet artwork()}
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
    {/snippet}
    {#if track.album_id}
      <a
        class="art"
        href={resolve('/(app)/albums/[id]', { id: String(track.album_id) })}
        aria-label={m.action_go_to_album()}
      >
        {@render artwork()}
      </a>
    {:else}
      <div class="art">{@render artwork()}</div>
    {/if}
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
      bind:this={seek}
      onpointerdowncapture={drag}
      onpointercancel={cancelDrag}
      onkeydowncapture={() => (keydown = true)}
      onkeydown={() => (keydown = false)}
    >
      <!-- The bars draw the progress; the slider over them, unseen but for its focus, takes it. -->
      {#key track.id}
        <div class="bars" class:measured={!!levels} aria-hidden="true">
          {#each bars as height, i (i)}
            <span class:played={i < played} style:height="{height}px"></span>
          {/each}
        </div>
      {/key}
      {#key sliderKey}
        <Slider
          bind:value={() => slider, preview}
          max={Math.max(engine.duration, 1)}
          label={m.player_progress()}
          valueText={at}
          onchange={(seconds) => {
            if (held !== null && keydown) return;
            held = null;
            player.seek(seconds);
            lyrics.view.seek++;
          }}
        />
      {/key}
    </div>
    <span>{formatClock(engine.duration)}</span>
  </div>

  <Controls {player} />

  <SongTabs {player} {lyrics} id={track.id} {onclose} />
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
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: minmax(0, 1fr);
    align-items: center;
    gap: 2px;
  }

  .bars span {
    min-width: 0;
    border-radius: 1px;
    background: rgba(255, 255, 255, 0.22);
  }

  @media (prefers-reduced-motion: no-preference) {
    .bars.measured span {
      transition: height 200ms ease;
    }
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
    /* Keep gaps on whole pixels so rounding cannot push the last bar out. */
    .bars {
      gap: 1px;
    }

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
