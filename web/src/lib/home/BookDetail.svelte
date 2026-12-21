<script lang="ts">
  import { resolve } from '$app/paths';
  import { cover, percent } from '../audiobooks/format';
  import { listen, stateOf } from '../audiobooks/listen.svelte';
  import type { Audiobook } from '../audiobooks/types';
  import { placeholder, tint } from '../components/cover';
  import { m } from '../paraglide/messages';
  import RoundPlay from './RoundPlay.svelte';

  let { book, shown }: { book: Audiobook; shown: boolean } = $props();
  const state = $derived(stateOf(book));
  const current = $derived(state.status === 'in_progress');
  const finished = $derived(state.status === 'finished');
  const progress = $derived(finished ? 100 : percent(book, state.position));
  const src = $derived(cover(book, 512));
  const title = $derived(book.title);
</script>

<div class="panel" class:shown inert={!shown} aria-hidden={!shown} style:--bk={tint(title)}>
  <div class="cover" style:background={placeholder(title)}>
    {#if src}<img {src} alt="" loading="lazy" />{/if}
  </div>
  <div class="text">
    <span class="label">
      {current ? m.book_continue() : finished ? m.book_finished() : m.book_new()}
    </span>
    <h3 {title}>{title}</h3>
    <p>{book.authors.join(', ')}</p>
    <div class="bottom">
      {#if current || finished}
        <div class="stats">
          <span>
            {finished
              ? m.book_finished()
              : m.book_player_chapter({ n: state.idx + 1, total: book.chapter_count })}
          </span>
          <span class="num">{progress}%</span>
        </div>
        {#if current}
          <div class="bar" aria-hidden="true"><div style:width="{progress}%"></div></div>
        {/if}
      {/if}
      <div class="actions">
        <RoundPlay
          size={44}
          label={state.playing
            ? m.action_pause({ title })
            : current
              ? m.home_resume_play({ title })
              : m.action_play({ title })}
          icon={state.playing ? 'pause' : 'play'}
          onclick={() => void listen(book.id)}
        />
        <a href={resolve('/(app)/audiobooks/[id]', { id: String(book.id) })}>
          {current || finished ? m.book_chapters() : m.home_book_details()}
        </a>
      </div>
    </div>
  </div>
</div>

<style>
  .panel {
    position: absolute;
    inset: 0;
    display: flex;
    gap: 26px;
    padding: 24px;
    background: linear-gradient(
      120deg,
      color-mix(in srgb, var(--bk) 50%, var(--surface-raised)),
      var(--surface-raised) 70%
    );
    opacity: 0;
    transition:
      opacity 0.45s ease 0.05s,
      transform 0.6s cubic-bezier(0.4, 0, 0.2, 1) 0.05s;
  }
  @media (prefers-reduced-motion: no-preference) {
    .panel:not(.shown) {
      transform: translateY(6px);
    }
  }
  .shown {
    opacity: 1;
  }
  .cover {
    flex: none;
    align-self: center;
    width: 228px;
    aspect-ratio: 2/3;
    overflow: hidden;
    border-radius: var(--radius-2xl);
    box-shadow: 0 20px 40px rgb(0 0 0 / 0.4);
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .text {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .label {
    font-size: var(--font-size-xs);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.12em;
    color: var(--text-muted);
  }
  h3 {
    margin: 6px 0 0;
    font-size: var(--font-size-h3);
    letter-spacing: -0.01em;
    line-height: 1.1;
  }
  p {
    margin: 2px 0 0;
    color: var(--text-2);
  }
  .bottom {
    margin-top: auto;
    padding-top: 12px;
  }
  .stats {
    display: flex;
    justify-content: space-between;
    gap: 6px;
    font-size: var(--font-size-md);
    color: var(--text-3);
  }
  .bar {
    height: 6px;
    margin-top: 8px;
    overflow: hidden;
    border-radius: 6px;
    background: var(--white-12);
  }
  .bar div {
    height: 100%;
    background: var(--accent);
  }
  .actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 12px;
  }
  a {
    display: flex;
    align-items: center;
    height: 44px;
    box-sizing: border-box;
    padding: 0 14px;
    border: 1px solid var(--white-16);
    border-radius: var(--radius-full);
    font-size: var(--font-size-md);
    font-weight: 600;
  }
  @container home (width > 900px) {
    h3,
    p {
      display: -webkit-box;
      overflow: hidden;
      -webkit-box-orient: vertical;
      -webkit-line-clamp: 4;
      line-clamp: 4;
    }
    p {
      -webkit-line-clamp: 2;
      line-clamp: 2;
    }
  }
  @container home (max-width:900px) {
    .panel {
      position: relative;
      grid-area: 1/1;
    }
  }
  @container book (max-width:520px) {
    .cover {
      width: clamp(96px, 35%, 228px);
    }
    .panel {
      padding: 16px;
      gap: 16px;
    }
  }
</style>
