<script lang="ts">
  import { resolve } from '$app/paths';
  import { createQuery } from '@tanstack/svelte-query';
  import Cover from '../components/Cover.svelte';
  import ProgressBar from '../components/ProgressBar.svelte';
  import Tabs from '../components/Tabs.svelte';
  import { m } from '../paraglide/messages';
  import { addBookmark, bookmarks } from './api';
  import BookBar from './BookBar.svelte';
  import BookControls from './BookControls.svelte';
  import Chapters from './Chapters.svelte';
  import {
    action,
    byline,
    clock,
    count,
    countdown,
    cover,
    duration,
    percent,
    remaining,
    series
  } from './format';
  import { stateOf } from './listen.svelte';
  import Marks from './Marks.svelte';
  import { appBook } from './player.svelte';
  import type { AudiobookDetail } from './types';

  let { detail }: { detail: AudiobookDetail } = $props();
  const player = appBook();
  const book = $derived(detail.book);
  const playback = $derived(stateOf(book));
  const ch = $derived(detail.chapters[playback.idx]);
  const marks = createQuery(() => bookmarks(book.id));
  let tab = $state('chapters');
  async function mark() {
    if (await addBookmark(book.id, playback.position)) tab = 'marks';
  }
</script>

<section aria-label={m.book_listening()}>
  <div class="art"><Cover seed={book.title} src={cover(book)} /></div>
  <div class="body">
    <strong class="label">
      {playback.playing
        ? m.book_listening()
        : playback.status === 'not_started'
          ? m.book_ready()
          : playback.status === 'finished'
            ? m.book_finished()
            : m.book_continue()}
    </strong>
    {#if book.series}<p class="series">{series(book)}</p>{/if}
    <h2><a href={resolve('/(app)/audiobooks/[id]', { id: String(book.id) })}>{book.title}</a></h2>
    <p>{byline(book)}</p>
    <small>
      {[book.genre, book.year, count(book), duration(book.duration_ms), book.format_summary]
        .filter(Boolean)
        .join(' · ')}
    </small>
    <div class="progress">
      {#if ch}
        <div class="line">
          <span>{m.book_chapter({ n: ch.idx + 1 })} · <b>{ch.title}</b></span>
          <span class="mono">
            {clock(playback.position - ch.start_ms)} / {clock(ch.end_ms - ch.start_ms)} · {countdown(
              ch.end_ms - playback.position,
              player.speed
            )}
          </span>
        </div>
        <ProgressBar
          label={ch.title}
          value={Math.max(0, Math.min(playback.position - ch.start_ms, ch.end_ms - ch.start_ms))}
          max={Math.max(1, ch.end_ms - ch.start_ms)}
        />
      {/if}
      <strong class="label">{m.book_whole()}</strong>
      <BookBar {detail} position={playback.position} />
      <div class="line">
        <span>{m.book_heard({ percent: percent(book, playback.position) })}</span><span>
          {remaining(book.duration_ms - playback.position, player.speed)}
        </span>
      </div>
    </div>
    <div class="controls">
      <BookControls {detail} large playLabel={action(playback.status)} onmark={mark} />
    </div>
  </div>
  <div class="side">
    <Tabs
      bind:value={tab}
      label={book.title}
      tabs={[
        { value: 'chapters', label: m.book_chapters() + ' ' + book.chapter_count },
        { value: 'marks', label: m.book_marks() + ' ' + (marks.data?.length ?? 0) }
      ]}
    >
      {#snippet panel(value)}
        <div class="scroll">
          {#if value === 'chapters'}
            <Chapters {detail} compact />
          {:else if marks.data}
            <Marks {detail} marks={marks.data} />
          {:else}<p>{marks.isError ? m.error_generic() : m.state_loading()}</p>{/if}
        </div>
      {/snippet}
    </Tabs>
  </div>
</section>

<style>
  section {
    box-sizing: border-box;
    display: flex;
    flex-wrap: wrap;
    gap: 28px;
    padding: 32px;
    border-radius: 28px;
    background:
      radial-gradient(ellipse at top left, #103846, transparent 46%),
      radial-gradient(ellipse at 29% 112%, #47321e, transparent 37%), var(--surface-raised);
  }
  .art {
    flex: 0 1 232px;
    max-width: 100%;
  }
  .body {
    flex: 1 1 330px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .side,
  .progress {
    border-radius: 20px;
    background: rgba(0, 0, 0, 0.38);
    border: 1px solid var(--white-08);
    padding: 16px;
  }
  .side {
    box-sizing: border-box;
    flex: 0 1 360px;
    min-width: 0;
    padding: 10px;
  }
  .side :global(.tabs-list) {
    max-width: 100%;
    box-sizing: border-box;
  }
  .side :global(.tabs-trigger) {
    padding: 0 10px;
    overflow-wrap: anywhere;
    min-width: 0;
  }
  .scroll {
    height: 440px;
    overflow: auto;
    padding: 4px;
  }
  h2 {
    font-size: clamp(32px, 4vw, 44px);
    line-height: 1;
    margin: 8px 0;
  }
  p {
    margin: 8px 0;
    font-size: 16px;
  }
  .series {
    font-size: 13px;
    font-weight: 600;
    color: var(--accent);
  }
  small,
  .line {
    color: var(--text-3);
    font-size: 13px;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
  }
  .label {
    font-size: 12px;
    text-transform: uppercase;
    letter-spacing: 0.13em;
    color: var(--text-3);
  }
  .progress {
    --bar-height: 10px;
    display: grid;
    gap: 10px;
    margin: 16px 0;
    background: var(--surface-field);
  }
  .progress .label {
    margin-top: 12px;
  }
  .mono {
    font-size: 12px;
  }
  .controls {
    display: grid;
    gap: 16px;
  }
  @media (max-width: 1350px) {
    .side {
      flex-grow: 1;
    }
    .art {
      flex-basis: 170px;
    }
  }
  @media (max-width: 800px) {
    section {
      padding: 18px;
      gap: 16px;
    }
    .art {
      flex-basis: 132px;
    }
    .scroll {
      height: 320px;
    }
  }
</style>
