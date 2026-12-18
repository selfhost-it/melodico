<script lang="ts">
  import { resolve } from '$app/paths';
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import ProgressBar from '../components/ProgressBar.svelte';
  import { m } from '../paraglide/messages';
  import { action, count, cover, duration, percent, remaining, series } from './format';
  import { listen, stateOf } from './listen.svelte';
  import { appBook } from './player.svelte';
  import type { Audiobook } from './types';

  let {
    book,
    compact = false,
    tabindex = 0
  }: { book: Audiobook; compact?: boolean; tabindex?: number } = $props();
  const playback = $derived(stateOf(book));
</script>

<article class:compact>
  <div class="art">
    <Cover src={cover(book, 256)} seed={book.title} />
    {#if !compact && (playback.status === 'finished' || playback.selected)}
      <strong class:active={playback.playing}>
        {playback.status === 'finished'
          ? m.book_finished()
          : playback.playing
            ? m.book_listening()
            : m.player_paused()}
      </strong>
    {/if}
  </div>
  <div class="info">
    {#if !compact && book.series}<small>{series(book)}</small>{/if}
    <a {tabindex} href={resolve('/(app)/audiobooks/[id]', { id: String(book.id) })}>{book.title}</a>
    <small>{book.authors.join(', ')}</small>
    {#if playback.status === 'in_progress'}
      <div class="progress">
        <div><ProgressBar label={book.title} value={percent(book, playback.position)} /></div>
        {#if !compact}{percent(book, playback.position)}%{/if}
      </div>
      <small class="left">
        {m.book_of({ n: playback.idx + 1, count: book.chapter_count })} · {remaining(
          book.duration_ms - playback.position,
          appBook().speed
        )}
      </small>
    {:else}
      <small>{duration(book.duration_ms)} · {count(book)}</small>
    {/if}
    {#if !compact && book.format_summary}<small>{book.format_summary}</small>{/if}
  </div>
  <button
    type="button"
    class="btn"
    {tabindex}
    aria-label={(playback.playing ? m.player_pause() : action(playback.status)) + ' ' + book.title}
    onclick={() => listen(book.id)}
  >
    <Icon name={playback.playing ? 'pause' : 'play'} filled />
  </button>
</article>

<style>
  article {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 10px;
  }
  .art {
    position: relative;
  }
  strong {
    position: absolute;
    top: 8px;
    left: 8px;
    background: var(--surface-island);
    border-radius: 20px;
    padding: 4px 10px;
    font-size: 12px;
  }
  .active {
    color: var(--on-accent);
    background: var(--accent);
  }
  .info {
    min-width: 0;
    flex: 1;
    display: grid;
    gap: 3px;
  }
  a,
  small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  a {
    font-weight: 700;
    font-size: 16px;
  }
  a:after {
    content: '';
    position: absolute;
    inset: 0;
  }
  a:hover {
    text-decoration: underline;
  }
  small,
  .progress {
    color: var(--text-muted);
    font-size: 12px;
  }
  .progress {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-block: 4px;
  }
  .progress div {
    flex: 1;
  }
  button {
    position: absolute;
    top: 42px;
    right: 10px;
    flex: none;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    padding: 0;
    background: var(--text);
    color: var(--bg);
    box-shadow: var(--shadow-button);
  }
  button:hover {
    background: var(--accent);
  }
  @media (hover: hover) {
    article:not(.compact, :hover, :focus-within) button {
      opacity: 0;
    }
  }
  .compact {
    flex-direction: row;
    align-items: center;
    gap: 16px;
    padding: 16px;
    background: var(--surface-raised);
    border-radius: 20px;
    border: 1px solid var(--white-06);
  }
  .compact .art {
    width: 88px;
  }
  .compact button {
    position: relative;
    top: auto;
    right: auto;
  }
  .left,
  .compact small:last-child {
    white-space: normal;
  }
  @media (max-width: 420px) {
    .compact {
      padding: 10px;
      gap: 10px;
    }
    .compact .art {
      width: 60px;
    }
  }
</style>
