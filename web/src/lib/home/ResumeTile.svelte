<script lang="ts">
  import { resolve } from '$app/paths';
  import { currentAlbum, nowOf } from '../albums/now';
  import type { components } from '../api/schema';
  import { onDestroy } from 'svelte';
  import { queryClient } from '../api/queries';
  import { booksKey } from '../audiobooks/api';
  import { cover, percent, remaining } from '../audiobooks/format';
  import { appBook } from '../audiobooks/player.svelte';
  import type { Audiobook } from '../audiobooks/types';
  import { placeholder } from '../components/cover';
  import Cover from '../components/Cover.svelte';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import { tracksOf } from '../player/sources';
  import { appPlayer } from '../player/app';
  import { albumCover, bookStats } from './home';
  import RoundPlay from './RoundPlay.svelte';
  import Tile from './Tile.svelte';

  type Resume = components['schemas']['Resume'];

  /** The music and book tiles share the layout. Their sources and play actions stay independent. */
  let { resume, book, count }: { resume?: Resume | null; book?: Audiobook; count?: number } =
    $props();
  const source = appBook();
  const active = $derived(source.detail?.book.id === book?.id && !!book);
  const stats = $derived(
    book ? bookStats(book, active && source.playing ? source : undefined) : null
  );
  const progress = $derived(book && stats ? percent(book, stats.position) : resume?.percent);
  const summary = $derived(
    book && count && count > 1
      ? `${m.home_books_in_progress({ count })} · ${progress}%`
      : `${progress}%`
  );
  const title = $derived(book?.title ?? resume?.title);
  const by = $derived(
    book
      ? [
          book.authors.join(', '),
          book.narrators.length ? m.home_book_narrator({ name: book.narrators.join(', ') }) : ''
        ]
          .filter(Boolean)
          .join(' · ')
      : artistName(resume?.artist)
  );
  let loading = false;
  let disposed = false;
  onDestroy(() => (disposed = true));

  async function playBook(id: number) {
    if (loading) return;
    if (active && source.playing) return source.pause();
    loading = true;
    try {
      await source.load(id, undefined, (fresh) => {
        if (disposed || book?.id !== id) return false;
        if (fresh.status === 'in_progress') return true;
        void queryClient.invalidateQueries({ queryKey: booksKey });
        return false;
      });
    } finally {
      loading = false;
    }
  }

  const at = $derived(resume ? nowOf(resume.id, currentAlbum()) : undefined);

  const playing = $derived(book ? active && source.playing : at === 'playing');

  async function play(album: Resume) {
    const player = appPlayer();
    if (at === 'playing') return player.pause();
    if (at === 'paused' || player.engine.track?.id === album.track_id) return player.resume();
    const tracks = await tracksOf({ kind: 'album', id: album.id, target: album.id });
    player.play(
      tracks,
      Math.max(
        0,
        tracks.findIndex((t) => t.id === album.track_id)
      )
    );
  }
</script>

<Tile
  label={book ? m.home_resume_book() : playing ? m.albums_now_playing() : m.home_resume()}
  span={5}
  glow={book ? placeholder(book.title) : undefined}
>
  {#snippet aside()}
    {#if progress !== undefined}
      <span class="percent num">{summary}</span>
    {/if}
  {/snippet}
  {#if title && (book || resume)}
    <div class="row">
      <span class="art">
        <Cover
          src={book ? cover(book, 256) : albumCover(resume!.id, resume!.cover_hash, 256)}
          seed={title}
        />
      </span>
      <div class="text">
        <h3 {title}>
          {#if book}
            <a href={resolve('/(app)/audiobooks/[id]', { id: String(book.id) })}>{title}</a>
          {:else if resume}
            <a href={resolve('/(app)/albums/[id]', { id: String(resume.id) })}>{title}</a>
          {/if}
        </h3>
        {#if by}<p class:wrap={!!book}>{by}</p>{/if}
        <p class="track" class:wrap={!!book}>
          {#if stats && book}
            {m.book_player_chapter({ n: stats.number, total: book.chapter_count })} ·
            {remaining(stats.remaining, source.speed)}
          {:else if resume}
            {m.home_resume_track({ number: resume.track_number, count: resume.track_count })}
          {/if}
        </p>
        <div class="bar" aria-hidden="true">
          <div style:width="{progress}%"></div>
        </div>
      </div>
      <RoundPlay
        label={playing ? m.action_pause({ title }) : m.home_resume_play({ title })}
        icon={playing ? 'pause' : 'play'}
        onclick={() => (book ? void playBook(book.id) : void play(resume!))}
      />
    </div>
  {:else}
    <p class="empty">{m.home_resume_empty()}</p>
  {/if}
</Tile>

<style>
  .percent {
    color: var(--text-2);
    font-size: var(--font-size-sm);
    font-weight: 600;
  }

  .row {
    display: flex;
    align-items: flex-end;
    gap: 20px;
    margin-top: auto;
  }

  .art {
    flex: none;
    width: 132px;
  }

  .art :global(.cover) {
    border-radius: var(--radius-2xl);
    box-shadow: var(--shadow-cover);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  /* A long title takes three lines at most; its whole text is in the tooltip. */
  h3 {
    display: -webkit-box;
    margin: 0;
    overflow: hidden;
    font-size: var(--font-size-h3);
    line-height: 1.1;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }

  h3 a:hover {
    text-decoration: underline;
  }

  p {
    margin: 0;
    overflow: hidden;
    color: var(--text-2);
    font-size: var(--font-size-md);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .wrap {
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .track {
    color: var(--text-3);
  }

  .bar {
    height: 4px;
    margin-top: 6px;
    overflow: hidden;
    border-radius: 2px;
    background: var(--white-18);
  }

  .bar div {
    height: 100%;
    border-radius: 2px;
    background: var(--accent);
  }

  .empty {
    color: var(--text-muted);
    font-size: var(--font-size-base);
    white-space: normal;
  }

  /* The tile is narrower than 400 px, its padding included. */
  @container tile (max-width: 350px) {
    .row {
      gap: 12px;
    }
    .art {
      width: 96px;
    }
  }
  @container tile (max-width: 270px) {
    .row {
      display: grid;
      grid-template-columns: 1fr auto;
    }
    .text {
      grid-column: 1 / -1;
      grid-row: 2;
    }
  }
</style>
