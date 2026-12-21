<script lang="ts">
  import Cover from '../components/Cover.svelte';
  import { m } from '../paraglide/messages';
  import { prefsQuery } from '../shell/session';
  import BookAuthors from './BookAuthors.svelte';
  import BookActions from './BookActions.svelte';
  import BookBar from './BookBar.svelte';
  import BookPlot from './BookPlot.svelte';
  import { captions, cover, duration, heroTitleSize, series } from './format';
  import { stateOf } from './listen.svelte';
  import { appBook } from './player.svelte';
  import type { AudiobookDetail } from './types';

  let { detail }: { detail: AudiobookDetail } = $props();
  const prefs = prefsQuery();
  const book = $derived(detail.book);
  const playback = $derived(stateOf(book));
  const caption = $derived(captions(book, playback, appBook().preferences.speedFor(book)));
  const fields = $derived(
    [
      book.narrators.length ? m.book_narrated({ name: book.narrators.join(', ') }) : null,
      book.year,
      duration(book.duration_ms)
    ].filter(Boolean)
  );
</script>

<section class="hero" aria-label={m.page_audiobook()}>
  {#if (prefs.data?.ambient ?? true) && book.ambient_color}
    <div class="ambient" aria-hidden="true" style:--ambient={book.ambient_color}></div>
  {/if}
  <div class="body">
    <div class="art" aria-hidden="true">
      <Cover seed={book.title} src={cover(book)} ratio="5 / 7" />
    </div>
    <div class="info">
      <p class="kind">{[m.page_audiobook(), book.genre].filter(Boolean).join(' · ')}</p>
      <h1 class="page-title" tabindex="-1" style:--size="{heroTitleSize(book.title)}px">
        {book.title}
      </h1>
      <p class="meta">
        {#if book.authors.length}<strong><BookAuthors {book} /></strong>{/if}
        {#each fields as field, i (i)}
          {#if i || book.authors.length}<span aria-hidden="true">·</span>{/if}
          <span>{field}</span>
        {/each}
        {#if book.format_summary}<span class="format">{book.format_summary}</span>{/if}
      </p>
      {#if book.series}<a href="#serie">{series(book)}</a>{/if}
      <div class="progress">
        <p>{m.book_progress_label()}</p>
        <BookBar {detail} position={playback.position} finished={playback.status === 'finished'} />
        <div class="caption"><span>{caption[0]}</span><span>{caption[1]}</span></div>
      </div>
      <BookActions {detail} />
    </div>
  </div>
  <BookPlot {book} />
</section>

<style>
  .hero {
    position: relative;
    isolation: isolate;
    border-radius: var(--radius-island);
    background: var(--surface-raised);
    display: grid;
    container: book-hero / inline-size;
    grid-template-columns: minmax(0, 1fr) auto;
  }
  .ambient {
    position: absolute;
    inset: 0;
    z-index: -1;
    border-radius: inherit;
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--ambient) 78%, var(--bg)),
      color-mix(in srgb, var(--ambient) 30%, var(--bg))
    );
  }
  .body {
    display: flex;
    align-items: flex-end;
    gap: 28px;
    padding: 32px;
  }
  .art {
    flex: none;
    width: 180px;
    max-width: 100%;
    align-self: flex-start;
    --radius-xl: 16px;
    --shadow-card: 0 30px 60px rgba(0, 0, 0, 0.5);
  }
  .info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  p,
  h1 {
    margin: 0;
  }
  .kind,
  .progress p {
    color: var(--text-2);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }
  h1 {
    font: 700 clamp(36px, 7cqw, var(--size)) / 0.92 var(--font-display);
    overflow-wrap: normal;
    /* Keep an unusually long single word readable without widening the page. */
    overflow-x: auto;
    padding-block: 0.15em;
    margin-block: -0.15em;
    letter-spacing: -0.04em;
    text-wrap: balance;
    outline: none;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    font-size: 17px;
    color: var(--text-2);
  }
  strong {
    overflow-wrap: anywhere;
  }
  strong,
  .format,
  a {
    font-weight: 600;
  }
  .format {
    margin-left: 4px;
    font-size: 12px;
    padding: 3px 9px;
    border: 1px solid var(--white-30);
    border-radius: var(--radius-full);
  }
  a {
    align-self: flex-start;
    color: var(--accent);
    margin-top: -4px;
  }
  a:hover {
    text-decoration: underline;
  }
  .progress {
    display: grid;
    gap: 8px;
    margin-top: 4px;
    max-width: 460px;
    color: var(--text-3);
  }
  .progress p {
    color: inherit;
    letter-spacing: 0.1em;
  }
  .caption {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 4px 12px;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .caption span:first-child {
    color: var(--text-2);
  }
  @container book-hero (max-width: 800px) {
    .body {
      padding: 20px;
      gap: 20px;
    }
  }
  @container book-hero (max-width: 600px) {
    .body {
      flex-direction: column;
      align-items: stretch;
    }
    .art {
      align-self: center;
    }
  }
</style>
