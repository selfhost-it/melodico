<script lang="ts">
  import { searchable } from '../openlibrary/openlibrary';
  import { resolve } from '$app/paths';
  import { bookPlayback } from '../authors/playback';
  import { can } from '../actions/actions';
  import { meQuery, serverQuery } from '../shell/session';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import { bookMenu, type RestoreFocus } from './menu';
  import Favorite from '../actions/Favorite.svelte';
  import NowBadge from '../albums/NowBadge.svelte';
  import Card from '../components/Card.svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { cover, duration, percent, playLabel, shortStatus, titleSize } from './format';
  import { listen, stateOf } from './listen.svelte';
  import BookAuthors from './BookAuthors.svelte';
  import type { Audiobook } from './types';

  const server = serverQuery();
  let {
    book,
    authorShelf = false,
    tabindex = 0,
    play = true,
    volume = false,
    thisBook = false,
    restore
  }: {
    book: Audiobook;
    authorShelf?: boolean;
    tabindex?: number;
    play?: boolean;
    volume?: boolean;
    thisBook?: boolean;
    restore?: RestoreFocus;
  } = $props();
  const playback = $derived(stateOf(book));
  const shelf = $derived(authorShelf || volume || !play);
  const subtitle = $derived.by(() => {
    if (thisBook) return m.book_this();
    if (!authorShelf) return shortStatus(book, playback);
    if (playback.status === 'finished') return m.book_finished();
    if (playback.status === 'in_progress')
      return m.book_of({ n: playback.idx + 1, count: book.chapter_count });
    return [duration(book.duration_ms), book.year].filter(Boolean).join(' · ');
  });
  const me = meQuery();
  let armed = $state(false);
</script>

{#snippet authors()}<BookAuthors {book} {tabindex} />{/snippet}

<!-- Render the tools only once a pointer or the keyboard reaches the card. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="book"
  class:thisBook
  onpointerenter={() => (armed = true)}
  onfocusin={() => (armed = true)}
>
  <Card
    title={book.title}
    artist={!shelf && book.authors.length ? authors : undefined}
    {subtitle}
    href={resolve('/(app)/audiobooks/[id]', { id: String(book.id) })}
    src={cover(book, authorShelf ? 256 : 512)}
    ratio="5 / 7"
    playLabel={authorShelf
      ? bookPlayback(book, playback.selected, playback.playing).playLabel
      : playLabel(book, playback)}
    playing={playback.playing}
    current={playback.selected}
    onplay={play && !thisBook ? () => listen(book.id) : undefined}
    {tabindex}
  >
    {#snippet overlay()}
      {#if !book.cover_hash}
        <div class="placeholder" aria-hidden="true">
          <span style:font-size={titleSize(book.title)}>{book.title}</span>
        </div>
      {/if}
      {#if playback.status === 'in_progress'}
        <span class="progress" aria-hidden="true" style:width="{percent(book, playback.position)}%"
        ></span>
      {/if}
      {#if volume && book.series_index !== null}
        <span class="volume num">{book.series_index}</span>
      {:else if !shelf && playback.selected}
        <span class="badge"><NowBadge playing={playback.playing} /></span>
      {:else if !shelf && playback.status === 'finished'}
        <span class="badge finished"><Icon name="check" size={12} />{m.book_finished()}</span>
      {/if}
      {#if armed && !shelf}
        <div class="tools">
          <Favorite
            kind="audiobook"
            id={book.id}
            title={book.title}
            favorite={book.favorite}
            {tabindex}
          />
          <DropdownMenu
            label={m.action_more({ title: book.title })}
            {...bookMenu(
              book,
              playback,
              { ...can(me.data), metadata: searchable(me.data, server.data?.features) },
              restore
            )}
            {tabindex}
          />
        </div>
      {/if}
    {/snippet}
  </Card>
</div>

<style>
  .book :global(.art) {
    box-shadow: var(--shadow-card);
    container-type: inline-size;
  }
  .book :global(.play) {
    z-index: 1;
  }
  .thisBook :global(.art) {
    outline: 2px solid var(--accent);
    outline-offset: 4px;
  }
  .thisBook :global(.subtitle) {
    color: var(--accent);
  }
  .volume {
    box-sizing: border-box;
    position: absolute;
    top: 10px;
    left: 10px;
    min-width: 26px;
    height: 26px;
    padding: 0 8px;
    border-radius: var(--radius-full);
    background: rgba(11, 11, 15, 0.8);
    color: var(--text);
    font-size: 12px;
    font-weight: 700;
    display: grid;
    place-items: center;
    pointer-events: none;
  }
  .placeholder {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: flex-end;
    padding: 11% 9%;
    background: linear-gradient(transparent 35%, rgb(0 0 0 / 65%));
    pointer-events: none;
  }
  .placeholder span {
    display: -webkit-box;
    overflow: hidden;
    -webkit-line-clamp: 5;
    line-clamp: 5;
    -webkit-box-orient: vertical;
    overflow-wrap: anywhere;
    color: white;
    font-family: var(--font-display);
    line-height: 0.96;
    font-weight: 700;
    letter-spacing: var(--tracking-display);
  }
  .progress {
    position: absolute;
    bottom: 0;
    left: 0;
    height: 4px;
    background: var(--accent);
    pointer-events: none;
  }
  .finished {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 9px;
    border-radius: var(--radius-full);
    background: rgba(11, 11, 15, 0.8);
    font-size: var(--font-size-xs);
    font-weight: 600;
  }
  .badge {
    position: absolute;
    top: 10px;
    left: 10px;
    pointer-events: none;
    transition: opacity 0.2s ease;
  }

  /* The tools take the top of the cover; the pause button still marks the book that plays. */
  :global(.card:hover) .badge,
  :global(.card:focus-within) .badge {
    opacity: 0;
  }

  .tools {
    z-index: 2;
    position: absolute;
    top: 8px;
    right: 8px;
    display: flex;
    gap: 2px;
    border-radius: var(--radius-full);
    background: rgba(11, 11, 15, 0.8);
    opacity: 0;
    transition: opacity 0.2s ease;
  }

  :global(.card:hover) .tools,
  :global(.card:focus-within) .tools,
  .tools:has(:global([aria-expanded='true'])) {
    opacity: 1;
  }
  @container (max-width: 100px) {
    .tools {
      top: 0;
      right: 0;
      max-width: 100%;
      gap: 0;
    }
    .badge {
      top: 4px;
      left: 2px;
    }
    .badge :global(.now) {
      padding-inline: 4px;
      gap: 3px;
    }
  }
</style>
