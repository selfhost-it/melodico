<script lang="ts">
  import { onDestroy } from 'svelte';
  import { nextIndex } from '../virtual/keys';
  import { resolve } from '$app/paths';
  import { cover, percent } from '../audiobooks/format';
  import { stateOf } from '../audiobooks/listen.svelte';
  import type { Audiobook } from '../audiobooks/types';
  import { placeholder, tint } from '../components/cover';
  import { m } from '../paraglide/messages';
  import BookDetail from './BookDetail.svelte';
  import Section from './Section.svelte';

  let { books }: { books: Audiobook[] } = $props();
  let active = $state<number | null>(null);
  const selected = $derived(books.find((b) => b.id === active) ?? books[0]);

  const hint = $props.id();
  let group: HTMLDivElement;
  let list: HTMLUListElement;
  let width = $state(0);
  let hover: ReturnType<typeof setTimeout> | undefined;
  const hasKeyboardFocus = () => group.querySelector(':focus-visible') !== null;
  const cancelHover = () => clearTimeout(hover);
  onDestroy(cancelHover);

  function select(id: number | null) {
    cancelHover();
    active = id;
  }

  function preview(event: PointerEvent, id: number) {
    if (event.pointerType === 'touch') return;
    cancelHover();
    if (selected.id === id || hasKeyboardFocus()) return;
    // In a stacked layout the pointer crosses other links on its way to the panel.
    // Wait until it rests on a row before switching the preview.
    if (width <= 900) hover = setTimeout(() => select(id), 350);
    else select(id);
  }

  function move(event: KeyboardEvent, index: number) {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const next = nextIndex(event.key, index, books.length, 1, books.length);
    if (next === null) return;
    event.preventDefault();
    list.querySelectorAll('a')[next]?.focus();
  }

  function leave(event: FocusEvent & { currentTarget: HTMLElement }) {
    // Switching previews makes the previously clicked control inert and can blur it.
    if (event.target instanceof Element && event.target.closest('[inert]')) return;
    if (!(event.relatedTarget instanceof Node && event.currentTarget.contains(event.relatedTarget)))
      select(null);
  }
</script>

<Section
  title={m.nav_audiobooks()}
  href={resolve('/(app)/audiobooks')}
  more={m.home_see_all_albums()}
>
  <div
    role="group"
    class="books"
    bind:this={group}
    bind:clientWidth={width}
    onfocusin={cancelHover}
    onpointerleave={() => {
      cancelHover();
      if (!hasKeyboardFocus()) select(null);
    }}
    onfocusout={leave}
  >
    <span id={hint} class="visually-hidden">{m.home_book_keys()}</span>
    <ul bind:this={list}>
      {#each books as book, index (book.id)}
        {@const state = stateOf(book)}
        {@const current = state.status === 'in_progress'}
        {@const progress = percent(book, state.position)}
        {@const status = current
          ? m.book_player_chapter({ n: state.idx + 1, total: book.chapter_count })
          : state.status === 'finished'
            ? m.book_finished()
            : m.book_new()}
        {@const src = cover(book, 128)}
        <li>
          <a
            class:active={selected === book}
            style:--bk={tint(book.title)}
            href={resolve('/(app)/audiobooks/[id]', { id: String(book.id) })}
            tabindex={selected === book ? 0 : -1}
            aria-describedby={hint}
            onpointermove={(event) => preview(event, book.id)}
            onpointerleave={cancelHover}
            onfocus={() => select(book.id)}
            onkeydown={(event) => move(event, index)}
          >
            <span class="art" style:background={placeholder(book.title)}>
              {#if src}<img {src} alt="" loading="lazy" />{/if}
            </span>
            <span class="text">
              <span class="title">{book.title}</span>
              <span class="meta">
                {[book.authors.join(', '), status].filter(Boolean).join(' · ')}
              </span>
            </span>
            {#if current}
              <span class="ring num" aria-hidden="true">
                <svg viewBox="0 0 30 30" fill="none" stroke-width="3">
                  <circle cx="15" cy="15" r="12" stroke="rgba(255,255,255,.2)" />
                  <circle
                    cx="15"
                    cy="15"
                    r="12"
                    stroke="var(--accent)"
                    stroke-linecap="round"
                    stroke-dasharray={(progress * 75.4) / 100 + ' 75.4'}
                    transform="rotate(-90 15 15)"
                  />
                </svg>
                {progress}
              </span>
            {/if}
          </a>
        </li>
      {/each}
    </ul>
    <div class="detail">
      {#each books as book (book.id)}
        <BookDetail {book} shown={selected === book} />
      {/each}
    </div>
  </div>
</Section>

<style>
  .books {
    display: grid;
    grid-template-columns: 380px minmax(0, 1fr);
    gap: 16px;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  a {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 12px;
    box-sizing: border-box;
    height: 51px;
    padding: 0 12px 0 8px;
    background: var(--surface-raised);
    border-radius: var(--radius-3xl);
    border: 1px solid var(--white-07);
    transition: border-color 0.4s ease 0.05s;
    text-decoration: none;
  }
  /* Fade the gradient independently, as background images switch in a single frame. */
  a::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    border-radius: inherit;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--bk) 45%, var(--surface-raised)),
      var(--surface-raised) 80%
    );
    opacity: 0;
    transition: opacity 0.4s ease 0.05s;
  }
  .active {
    border-color: var(--white-14);
  }
  .active::before {
    opacity: 1;
  }
  .art {
    flex: none;
    width: 26px;
    height: 39px;
    border-radius: 5px;
    overflow: hidden;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .title,
  .meta {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .title {
    font-size: var(--font-size-md);
    font-weight: 600;
  }
  .meta {
    font-size: var(--font-size-sm);
    color: var(--text-muted);
  }
  .ring {
    display: grid;
    place-items: center;
    position: relative;
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background: rgb(11 11 15 / 0.75);
    font-size: 0.625rem;
    font-weight: 700;
  }
  svg {
    position: absolute;
    inset: 0;
    width: 100%;
  }
  .detail {
    container: book / inline-size;
    position: relative;
    box-sizing: border-box;
    min-height: 392px;
    overflow: hidden;
    border-radius: var(--radius-dialog);
    border: 1px solid var(--white-07);
    background: var(--surface-raised);
    transition: border-color 0.2s ease;
  }
  .detail:is(:hover, :focus-within) {
    border-color: var(--white-14);
  }
  @container home (max-width:900px) {
    .books {
      grid-template-columns: minmax(0, 1fr);
    }
    .detail {
      display: grid;
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
