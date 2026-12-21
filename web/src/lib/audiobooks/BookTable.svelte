<script lang="ts">
  import { resolve } from '$app/paths';
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import VirtualTable from '../virtual/VirtualTable.svelte';
  import { cover, duration, percent, playLabel } from './format';
  import { listen, stateOf } from './listen.svelte';
  import BookAuthors from './BookAuthors.svelte';
  import type { Audiobook } from './types';

  let { books, active = $bindable(0) }: { books: Audiobook[]; active?: number } = $props();
  let table: { focusRow(index: number, align?: 'start' | 'auto'): Promise<void> } | undefined =
    $state();
  export function focusRow(index: number, align?: 'start' | 'auto') {
    return table?.focusRow(index, align);
  }

  const columns = $derived([
    { label: m.albums_sort_title(), width: 'minmax(0, 3fr)', min: 160 },
    { label: m.book_author(), width: 'minmax(0, 2fr)', min: 100, rank: 2 },
    { label: m.book_narrator(), width: 'minmax(0, 2fr)', min: 100, rank: 5 },
    { label: m.book_chapters(), width: '72px', numeric: true, rank: 4 },
    { label: m.column_duration(), width: '112px', numeric: true, rank: 3 },
    { label: m.book_listened(), width: '140px', rank: 1 },
    { label: m.albums_column_actions(), width: '56px', hideLabel: true }
  ]);
</script>

<VirtualTable
  bind:this={table}
  bind:active
  rows={books}
  {columns}
  rowHeight={60}
  label={m.nav_audiobooks()}
>
  {#snippet cell(book, column, tabindex)}
    {#if column === 0}
      <span class="title">
        <a
          class="thumb"
          href={resolve('/(app)/audiobooks/[id]', { id: String(book.id) })}
          tabindex="-1"
          aria-hidden="true"
        >
          <Cover src={cover(book, 64)} seed={book.title} ratio="32 / 44" />
        </a>
        <a href={resolve('/(app)/audiobooks/[id]', { id: String(book.id) })} {tabindex}>
          {book.title}
        </a>
      </span>
    {:else if column === 1}
      <BookAuthors {book} {tabindex} />
    {:else if column === 2}
      <span class="muted">{book.narrators.join(', ')}</span>
    {:else if column === 3}
      {book.chapter_count}
    {:else if column === 4}
      {duration(book.duration_ms)}
    {:else if column === 5}
      {@const playback = stateOf(book)}
      {@const finished = playback.status === 'finished'}
      {@const progress = finished ? 100 : percent(book, playback.position)}
      <span class="muted listening num">
        {#if playback.status === 'not_started'}
          {m.book_new()}
        {:else}
          <span class="track" aria-hidden="true">
            <span class:finished style:width="{progress}%"></span>
          </span>
          {finished ? m.book_finished() : progress + '%'}
        {/if}
      </span>
    {:else}
      {@const playback = stateOf(book)}
      <button
        type="button"
        class="btn btn-icon"
        aria-label={playLabel(book, playback)}
        onclick={() => listen(book.id)}
        {tabindex}
      >
        <Icon name={playback.playing ? 'pause' : 'play'} size={18} filled />
      </button>
    {/if}
  {/snippet}
</VirtualTable>

<style>
  .title,
  .listening {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .title a:not(.thumb) {
    overflow: hidden;
    text-overflow: ellipsis;
    font-weight: 600;
  }
  .thumb {
    flex: 0 0 32px;
    -webkit-touch-callout: none;
  }
  .thumb :global(.cover) {
    border-radius: 4px;
  }
  .muted {
    color: var(--text-muted);
  }
  .listening {
    font-size: var(--font-size-sm);
    gap: 8px;
  }
  .track {
    flex: 1;
    height: 3px;
    border-radius: 2px;
    background: var(--white-12);
  }
  .track span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
  }
  .track .finished {
    background: #8a8a93;
  }
</style>
