<script lang="ts">
  import { type Snippet } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { prefersReducedMotion } from 'svelte/motion';
  import Icon from '../../components/Icon.svelte';
  import { m } from '../../paraglide/messages';
  import type { Player } from '../player.svelte';
  import { currentLine } from './lyrics';

  let {
    player,
    lines,
    seek,
    attribution
  }: {
    player: Player;
    lines: { start?: number | null; value: string }[];
    seek: number;
    attribution: Snippet;
  } = $props();

  let box: HTMLDivElement;
  let height = $state(0);
  let width = $state(0);
  let active = $state(-1);
  let manual = $state(false);
  let cursor = $state<number | null>(null);
  let above = $state(false);
  let mounted = false;
  const target = $derived(Math.max(0, active));

  // Poll the unrounded clock only while this tab is visible and the track is playing.
  // Position changes also trigger an immediate update on a paused or pending seek.
  $effect(() => {
    const engine = player.engine;
    const playing = engine.state === 'playing';
    void engine.position;
    void lines;
    let frame = 0;
    function update() {
      active = currentLine(lines, engine.precisePosition);
      if (playing) frame = requestAnimationFrame(update);
    }
    update();
    return () => cancelAnimationFrame(frame);
  });

  function row(index: number) {
    return box.children[index] as HTMLButtonElement;
  }

  function goal() {
    const line = row(target);
    const center = line.offsetTop + line.offsetHeight / 2;
    return Math.max(0, Math.min(center - height / 3, box.scrollHeight - height));
  }

  function aim() {
    if (manual && lines.length) above = goal() < box.scrollTop;
  }

  function follow() {
    manual = false;
    cursor = null;
  }

  // A committed waveform seek brings the lyrics back even when it stays within a line.
  $effect(() => {
    void seek;
    follow();
  });

  $effect(() => {
    if (!height || !width || !lines.length) return;
    if (manual) {
      aim();
      return;
    }
    const line = row(target);
    // Keep the single tab stop on the focused line as the playback clock advances.
    if (document.activeElement?.parentElement === box && document.activeElement !== line) {
      line.focus({ preventScroll: true });
    }
    const from = box.scrollTop;
    const initial = !mounted;
    mounted = true;
    if (prefersReducedMotion.current) {
      const visible =
        line.offsetTop >= from + 24 && line.offsetTop + line.offsetHeight <= from + height - 40;
      if (initial || !visible) box.scrollTop = line.offsetTop - 24;
      return;
    }
    const to = goal();
    if (initial || from === to) {
      box.scrollTop = to;
      return;
    }
    const start = performance.now();
    function step(now: number) {
      const progress = Math.max(0, Math.min(1, (now - start) / 250));
      box.scrollTop = from + (to - from) * cubicOut(progress);
      if (progress < 1) frame = requestAnimationFrame(step);
    }
    let frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  });

  function reading() {
    manual = true;
  }

  function back() {
    follow();
    row(target).focus({ preventScroll: true });
  }

  function navigate(event: KeyboardEvent, index: number) {
    const keys: Record<string, number> = {
      ArrowDown: index + 1,
      ArrowUp: index - 1,
      Home: 0,
      End: lines.length - 1
    };
    if (event.key === 'PageDown' || event.key === 'PageUp') reading();
    if (!Object.hasOwn(keys, event.key)) return;
    event.preventDefault();
    reading();
    cursor = Math.max(0, Math.min(lines.length - 1, keys[event.key]));
    const line = row(cursor);
    line.focus({ preventScroll: true });
    line.scrollIntoView({ block: 'nearest' });
  }
</script>

<div
  role="group"
  aria-label={m.lyrics_title()}
  tabindex="-1"
  class="lyrics-scroll verses"
  bind:this={box}
  bind:clientHeight={height}
  bind:clientWidth={width}
  onwheel={reading}
  ontouchmove={reading}
  onscroll={aim}
  onpointerdown={(event) => {
    if (event.target === box && event.offsetX >= box.clientWidth) reading();
  }}
>
  {#each lines as line, i (i)}
    <button
      type="button"
      aria-current={active === i ? 'true' : undefined}
      aria-label={line.value ? undefined : m.lyrics_break()}
      tabindex={(cursor ?? target) === i ? 0 : -1}
      onkeydown={(event) => navigate(event, i)}
      onclick={() => {
        if (line.start != null) player.seek(line.start / 1000);
        follow();
      }}
    >
      {#if line.value}{line.value}{:else}<Icon name="track" size={20} />{/if}
    </button>
  {/each}
  {@render attribution()}
</div>
{#if manual}
  <button type="button" class="back" onclick={back}>
    <span><Icon name={above ? 'chevron-up' : 'chevron-down'} size={16} /></span>
    {m.lyrics_back()}
  </button>
{/if}

<style>
  .verses {
    scroll-padding: 32px 0 56px;
  }

  .verses button {
    display: block;
    position: relative;
    box-sizing: border-box;
    width: 100%;
    min-height: 44px;
    padding: 9px 12px;
    background: transparent;
    border: 0;
    border-radius: 10px;
    color: var(--text-muted);
    font: 700 20px/26px var(--font-display);
    letter-spacing: -0.01em;
    text-align: left;
    text-wrap: balance;
    overflow-wrap: anywhere;
    outline-offset: -3px;
    cursor: pointer;
  }

  .verses button:hover {
    background: var(--white-06);
  }

  .verses button[aria-current] {
    color: var(--text-strong);
  }

  .verses button[aria-current]::before {
    content: '';
    position: absolute;
    inset: 11px auto 11px 0;
    width: 3px;
    border-radius: 2px;
    background: var(--accent);
  }

  .back {
    position: absolute;
    align-self: center;
    bottom: 8px;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 44px;
    padding: 0 18px 0 14px;
    border: 1px solid var(--white-12);
    border-radius: 999px;
    background: var(--surface-high);
    color: var(--text);
    font: 600 13px var(--font-ui);
    cursor: pointer;
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.4);
  }

  .back span {
    display: flex;
    color: var(--accent);
  }

  @media (prefers-reduced-motion: no-preference) {
    .verses button {
      transition: color 150ms;
    }
  }
</style>
