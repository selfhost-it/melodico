<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import { dismiss, toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { chapterLabel, chapterTitle, isGeneric, window as chapterWindow } from './chapters';
  import { clock, placeMissing } from './format';
  import { listen, stateOf } from './listen.svelte';
  import { UNDO_MS } from './playback.svelte';
  import { appBook } from './player.svelte';
  import type { AudiobookDetail } from './types';

  let { detail }: { detail: AudiobookDetail } = $props();
  let expanded = $state(false);
  let table = $state<HTMLDivElement>();
  let undo: number | undefined;
  const playback = $derived(stateOf(detail.book));
  const chapters = $derived(detail.chapters);
  const range = $derived(chapterWindow(chapters.length, playback.idx, playback.status, expanded));
  // The place is past every chapter here: none is the current one, and each starts when selected.
  const missing = $derived(placeMissing(detail.book, playback));

  async function expand(index: number) {
    expanded = true;
    await tick();
    table?.querySelector<HTMLButtonElement>(`[data-chapter="${index}"]`)?.focus();
  }

  function jump(at: number) {
    // The undo needs the place as it is now, not as the saves after the jump change it.
    const from = detail;
    const previous = playback.selected ? playback.position : from.book.progress?.position_ms;
    appBook().play(from, at);
    if (undo !== undefined) dismiss(undo);
    if (previous !== undefined && previous !== at) {
      undo = toast(m.book_jump_back(), UNDO_MS, {
        label: m.book_jump_undo(),
        run: () => appBook().play(from, previous)
      });
    }
  }

  onDestroy(() => {
    if (undo !== undefined) dismiss(undo);
  });
</script>

{#snippet progress(start: number, length: number)}
  {@const at = Math.max(0, Math.min(length, playback.position - start))}
  <span class="progress num">
    <span class="track" aria-hidden="true">
      <span style:width="{(100 * at) / Math.max(1, length)}%"></span>
    </span>
    {m.book_chapter_time({ time: clock(at), total: clock(length) })}
  </span>
{/snippet}

{#snippet more(label: string, index: number)}
  <div role="row">
    <div role="cell" aria-colspan="5">
      <button type="button" class="more" onclick={() => expand(index)}>{label}</button>
    </div>
  </div>
{/snippet}

{#if chapters.length <= 1}
  <button type="button" class="title whole" onclick={() => listen(detail.book.id)}>
    {m.book_whole()}
    {@render progress(0, detail.book.duration_ms)}
  </button>
{:else}
  <div role="table" aria-label={m.book_chapters()} bind:this={table}>
    <div role="row" class="grid columns">
      <span role="columnheader">#</span>
      <span role="columnheader">{m.column_title()}</span>
      <span role="columnheader" class="start">{m.book_col_start()}</span>
      <span role="columnheader" class="duration">{m.albums_column_duration()}</span>
      <span role="columnheader">
        <span class="visually-hidden">{m.albums_column_actions()}</span>
      </span>
    </div>
    {#if range.start}
      {@render more(m.book_earlier_count({ count: range.start }), 0)}
    {/if}
    {#each chapters.slice(range.start, range.end) as ch (ch.idx)}
      {@const current = playback.status === 'in_progress' && !missing && ch.idx === playback.idx}
      {@const done =
        playback.status === 'finished' ||
        missing ||
        (playback.status === 'in_progress' && ch.idx < playback.idx)}
      {@const length = ch.end_ms - ch.start_ms}
      <div role="row" class="grid chapter num" class:current class:done>
        <span role="cell">
          <span class="dot" aria-hidden="true">
            {#if done}
              <Icon name="check" size={13} />
            {:else if current && playback.playing}
              <span class="bars"><i></i><i></i><i></i></span>
            {:else if current}
              <Icon name="play" size={12} />
            {:else if !isGeneric(ch.title)}
              {ch.idx + 1}
            {/if}
          </span>
        </span>
        <span role="cell">
          <button
            type="button"
            class="title"
            data-chapter={ch.idx}
            aria-current={current ? 'true' : undefined}
            aria-label={chapterLabel(ch, current, done, playback.position, playback.playing)}
            onclick={() => (current ? listen(detail.book.id) : jump(ch.start_ms))}
          >
            <span class="name">{chapterTitle(ch)}</span>
          </button>
          {#if current}{@render progress(ch.start_ms, length)}{/if}
        </span>
        <span role="cell" class="start">{clock(ch.start_ms)}</span>
        <span role="cell" class="duration">{clock(length)}</span>
        <span role="cell" class="action">
          {#if current}
            <button
              type="button"
              class="restart"
              title={m.book_chapter_restart_title()}
              aria-label={m.book_chapter_restart({ n: ch.idx + 1 })}
              onclick={() => jump(ch.start_ms)}
            >
              <Icon name="refresh" size={15} /><span>{m.book_chapter_restart_short()}</span>
            </button>
          {:else}
            <span class="hint" aria-hidden="true">
              <Icon name="play" size={14} /><span>{m.book_restart()}</span>
            </span>
          {/if}
        </span>
      </div>
    {/each}
    {#if range.end < chapters.length}
      {@render more(m.book_later_count({ count: chapters.length - range.end }), range.end)}
    {/if}
  </div>
{/if}

<style>
  [role='table'] {
    container-type: inline-size;
  }
  .grid {
    display: grid;
    grid-template-columns: 44px minmax(0, 1fr) 96px 80px 140px;
    align-items: center;
    gap: 12px;
    padding: 0 12px;
  }
  .columns {
    padding-bottom: 10px;
    border-bottom: 1px solid rgba(255, 255, 255, 0.1);
    color: #8a8a93;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }
  .grid > :first-child {
    justify-self: center;
  }
  .chapter {
    position: relative;
    min-height: 56px;
    border-radius: 10px;
    color: var(--text);
    font-weight: 500;
  }
  .done {
    color: #8a8a93;
  }
  .chapter:hover,
  .chapter:focus-within,
  .more:hover {
    background: var(--white-04);
    color: var(--text);
  }
  .chapter.current {
    background: var(--white-07);
    font-weight: 700;
  }
  .dot {
    box-sizing: border-box;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    color: var(--text-3);
    font-size: 12px;
    font-weight: 700;
    border-radius: 50%;
    border: 1px solid rgba(255, 255, 255, 0.28);
  }
  .done .dot {
    border-color: var(--white-14);
    color: var(--text-muted);
  }
  .current .dot {
    background: var(--accent);
    color: var(--on-accent);
    border: none;
  }
  .bars {
    display: flex;
    gap: 2px;
    align-items: end;
  }
  i {
    width: 2px;
    height: 11px;
    background: currentColor;
    transform-origin: bottom;
    animation: pulse 0.65s ease-in-out infinite alternate;
  }
  i:nth-child(2) {
    animation-delay: -0.3s;
  }
  i:last-child {
    animation-delay: -0.6s;
  }
  @keyframes pulse {
    from {
      transform: scaleY(0.3);
    }
  }
  button {
    border: 0;
    background: transparent;
    padding: 0;
    color: inherit;
    font: inherit;
    cursor: pointer;
    text-align: left;
  }
  .title {
    width: 100%;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    min-height: 48px;
    align-content: center;
    gap: 6px;
  }
  .current .title {
    min-height: 0;
    margin-bottom: 6px;
  }
  .chapter .title::after {
    content: '';
    position: absolute;
    inset: 0;
  }
  .name {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .progress {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 500;
  }
  .track,
  .track span {
    display: block;
    height: 3px;
    border-radius: 2px;
  }
  .track {
    flex: 1;
    max-width: 420px;
    background: var(--white-14);
  }
  .track span {
    background: var(--accent);
  }
  .start,
  .duration {
    text-align: right;
  }
  .chapter .start {
    color: var(--text-muted);
  }
  .chapter .start,
  .chapter .duration {
    font-size: 13px;
    font-weight: 400;
  }
  .action {
    justify-self: end;
  }
  .hint,
  .restart {
    display: flex;
    align-items: center;
    gap: 7px;
    white-space: nowrap;
    font-size: 13px;
    font-weight: 600;
    height: 36px;
  }
  .restart {
    position: relative;
    border-radius: var(--radius-full);
    border: 1px solid rgba(255, 255, 255, 0.22);
    padding: 0 14px 0 12px;
  }
  .restart:hover {
    background: var(--white-08);
  }
  .hint {
    visibility: hidden;
    color: var(--text-3);
  }
  .chapter:hover .hint,
  .chapter:focus-within .hint {
    visibility: visible;
  }
  .more {
    width: 100%;
    min-height: 48px;
    font-size: 13px;
    font-weight: 600;
    padding: 0 12px;
    color: var(--text-3);
    border-bottom: 1px solid var(--white-06);
  }
  @container (max-width:799px) {
    .grid {
      grid-template-columns: 44px minmax(0, 1fr) 80px 44px;
    }
    .start,
    .hint span,
    .restart span {
      display: none;
    }
    .restart,
    .hint {
      width: 44px;
      height: 44px;
      justify-content: center;
      padding: 0;
    }
  }
  @container (max-width:500px) {
    .grid {
      grid-template-columns: 44px minmax(0, 1fr) 44px;
      gap: 6px;
      padding: 0;
    }
    .duration {
      display: none;
    }
  }
</style>
