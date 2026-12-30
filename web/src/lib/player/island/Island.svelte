<script lang="ts">
  import { afterNavigate } from '$app/navigation';
  import BookPill from './BookPill.svelte';
  import BookPanel from './BookPanel.svelte';
  import { appBook } from '../../audiobooks/player.svelte';
  import { onDestroy, tick } from 'svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import Pill from './Pill.svelte';
  import { m } from '../../paraglide/messages';
  import { appRadio } from '../../radio/listen.svelte';
  import RadioPill from './RadioPill.svelte';
  import { appPlayer } from '../app';
  import { artistsOf, coverOf } from '../now';
  import { shortcutOf } from '../shortcuts';
  import { lyricImports } from './lyrics-query.svelte';
  import Panel from './Panel.svelte';
  import RadioPanel from './RadioPanel.svelte';
  import Vinyl from './Vinyl.svelte';

  const book = appBook();
  const player = appPlayer();
  const engine = player.engine;
  const lyrics = lyricImports(engine);
  const track = $derived(player.queue.current);
  const artist = $derived(track ? artistsOf(track) : '');
  const radio = appRadio();
  const station = $derived(radio.live(!!track));
  const source = $derived(book.detail ? 'book' : station ? 'radio' : track ? 'music' : null);

  let phase = $state<'closed' | 'in' | 'out'>('closed');
  let openedFor = $state<typeof source>(null);
  const expanded = $derived(phase === 'in');
  let timer: ReturnType<typeof setTimeout>;
  let wrap: HTMLElement | undefined = $state();
  let opener: HTMLButtonElement | undefined = $state();

  function dismiss() {
    clearTimeout(timer);
    phase = 'closed';
    openedFor = null;
    radio.expanded = false;
  }

  onDestroy(dismiss);
  afterNavigate(() => close(false));
  $effect(() => {
    if (openedFor !== null && openedFor !== source) dismiss();
  });

  function close(focus = true) {
    if (!expanded) return;
    if (focus) opener?.focus({ preventScroll: true });
    function finish() {
      // A stopped station may give way to a different opener when its panel disappears.
      const restore = focus && document.activeElement === opener;
      dismiss();
      if (restore) void tick().then(() => opener?.focus({ preventScroll: true }));
    }
    if (prefersReducedMotion.current) finish();
    else {
      phase = 'out';
      timer = setTimeout(finish, 160);
    }
  }

  function toggle() {
    if (expanded) close();
    else if (phase === 'closed') {
      openedFor = source;
      phase = 'in';
      radio.expanded = source === 'radio';
    }
  }

  async function exitBook() {
    dismiss();
    if (!track) radio.station = null;
    void book.stop();
    await tick();
    (opener ?? document.getElementById('main'))?.focus({ preventScroll: true });
  }

  function lyricsKey(event: KeyboardEvent) {
    if (source !== 'music' || event.repeat || shortcutOf(event) !== 'lyrics') return;
    if (document.querySelector('[role="dialog"], [role="alertdialog"], .menu')) return;
    event.preventDefault();
    if (expanded && lyrics.view.tab === 'lyrics') return close();
    lyrics.view.tab = 'lyrics';
    if (!expanded) toggle();
    void tick().then(() =>
      wrap?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus()
    );
  }

  function outside(event: PointerEvent) {
    // The lyrics confirmation is portalled outside the player, including its backdrop.
    if (document.querySelector('[data-lyrics-preview]')) return;
    const target = event.target;
    if (target instanceof Element && !wrap?.contains(target) && !target.closest('.menu'))
      close(false);
  }
</script>

<svelte:window onkeydown={lyricsKey} />
<svelte:document onpointerdown={outside} />

{#if book.detail || station || track}
  <div class="wrap" bind:this={wrap}>
    {#if book.detail && book.chapter}
      <BookPill
        book={book.detail.book}
        chapter={book.chapter}
        bind:opener
        {expanded}
        onopen={toggle}
      />
    {:else if station}
      <RadioPill {station} bind:opener {expanded} onopen={toggle} />
    {:else if track}
      <Pill
        bind:opener
        {expanded}
        onopen={toggle}
        label={artist
          ? m.player_open({ title: track.title, artist })
          : m.player_open_track({ title: track.title })}
        progress={engine.duration > 0 ? engine.position / engine.duration : 0}
        actionLabel={player.playing ? m.player_pause() : m.player_play()}
        actionIcon={player.playing ? 'pause' : 'play'}
        onaction={() => player.toggle()}
      >
        {#snippet art()}
          <Vinyl
            src={coverOf(track, 64)}
            seed={track.album ?? track.title}
            size={32}
            spinning={player.playing}
          />
        {/snippet}
        {#snippet text()}<strong>{track.title}</strong>{artist ? ' · ' + artist : ''}{/snippet}
        {#snippet end()}{@render equalizer(player.playing)}{/snippet}
      </Pill>
    {/if}

    {#if phase !== 'closed' && openedFor === source}
      {#if book.detail}
        <BookPanel onexit={exitBook} {phase} {player} onclose={() => close()} />
      {:else if station}
        <RadioPanel {phase} {player} {station} onclose={() => close()} />
      {:else if track}
        <Panel {phase} {player} {track} {lyrics} onclose={() => close()} />
      {/if}
    {/if}
  </div>
{/if}

{#snippet equalizer(playing: boolean)}
  <span class="eq" class:paused={!playing} aria-hidden="true">
    <span></span><span></span><span></span>
  </span>
{/snippet}

<style>
  .wrap {
    position: relative;
    min-width: 0;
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

  @keyframes eq {
    0%,
    100% {
      transform: scaleY(0.3);
    }

    50% {
      transform: scaleY(1);
    }
  }
</style>
