<script lang="ts">
  import Button from '../components/Button.svelte';
  import Cover from '../components/Cover.svelte';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import { m } from '../paraglide/messages';
  import BookBar from './BookBar.svelte';
  import BookmarkDialog from './BookmarkDialog.svelte';
  import {
    action,
    byline,
    clock,
    count,
    cover,
    duration,
    percent,
    remaining,
    series
  } from './format';
  import { listen, stateOf } from './listen.svelte';
  import { appBook } from './player.svelte';
  import type { AudiobookDetail } from './types';

  let { detail }: { detail: AudiobookDetail } = $props();
  const book = $derived(detail.book);
  const playback = $derived(stateOf(book));
  const ongoing = $derived(playback.status === 'in_progress');
  const ch = $derived(detail.chapters[playback.idx]);
  const resume = $derived(
    playback.playing
      ? m.player_pause()
      : ongoing
        ? m.book_resume_at({
            n: playback.idx + 1,
            time: clock(playback.position - (ch?.start_ms ?? 0))
          })
        : action(playback.status)
  );

  function finish() {
    appBook().finish(book.id, book.duration_ms);
  }
</script>

<header>
  <div class="art"><Cover seed={book.title} src={cover(book)} /></div>
  <div class="info">
    <strong>{[m.page_audiobook(), book.genre].filter(Boolean).join(' · ')}</strong>
    <h1 class="page-title" tabindex="-1">{book.title}</h1>
    <p>{byline(book)}</p>
    <span>
      {[count(book), duration(book.duration_ms), book.year, series(book)]
        .filter(Boolean)
        .join(' · ')}
    </span>
    <div class="progress">
      <BookBar {detail} position={playback.position} />
      <div class="caption">
        {#if ongoing}
          <span>
            {m.book_heard({ percent: percent(book, playback.position) })} · {m.book_of({
              n: playback.idx + 1,
              count: book.chapter_count
            })}
          </span>
          <span>{remaining(book.duration_ms - playback.position, appBook().speed)}</span>
        {:else}<span>
            {playback.status === 'finished' ? m.book_finished() : m.book_new()}
          </span><span>{duration(book.duration_ms)}</span>{/if}
      </div>
    </div>
    <div class="actions">
      <Button
        size="lg"
        variant="primary"
        icon={playback.playing ? 'pause' : 'play'}
        onclick={() => listen(book.id)}
      >
        {resume}
      </Button>
      {#if ongoing}<Button size="lg" icon="refresh" onclick={() => appBook().play(detail, 0)}>
          {m.book_restart()}
        </Button>{/if}
      <BookmarkDialog id={book.id} position={playback.position} />
      {#if playback.status !== 'finished'}<DropdownMenu
          label={m.action_more({ title: book.title })}
          items={[{ icon: 'check', label: m.book_finish(), onSelect: finish }]}
        />{/if}
    </div>
  </div>
</header>

<style>
  header {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 36px;
    border-radius: 28px;
    padding: 36px;
    background:
      radial-gradient(ellipse at 87% 0%, #483317, transparent 58%),
      linear-gradient(120deg, #0d2530, #10151b);
  }
  .art {
    flex: 0 1 260px;
    max-width: 100%;
  }
  .info {
    flex: 1 1 440px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  strong {
    font-size: 12px;
    letter-spacing: 0.13em;
    text-transform: uppercase;
  }
  h1 {
    font-size: clamp(36px, 5vw, 64px);
    line-height: 1;
    margin: 8px 0;
  }
  p {
    font-size: 17px;
    margin: 12px 0;
  }
  span {
    color: var(--text-3);
  }
  .progress {
    max-width: 640px;
    margin: 22px 0;
  }
  .caption,
  .actions {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }
  .caption {
    margin-top: 8px;
    justify-content: space-between;
    font-size: 13px;
  }
  .actions :global(.btn) {
    white-space: normal;
    max-width: 100%;
  }
  @media (max-width: 1100px) {
    header {
      gap: 20px;
      padding: 22px;
    }
    .art {
      flex-basis: 160px;
    }
  }
  @media (max-width: 500px) {
    header {
      padding: 16px;
    }
    .actions :global(.btn) {
      padding-inline: 14px;
    }
  }
</style>
