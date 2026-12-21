<script lang="ts">
  import { cover } from '../../audiobooks/format';
  import { appBook } from '../../audiobooks/player.svelte';
  import type { Audiobook, AudiobookChapter } from '../../audiobooks/types';
  import Cover from '../../components/Cover.svelte';
  import { m } from '../../paraglide/messages';
  import Pill from './Pill.svelte';

  let {
    book,
    chapter,
    expanded,
    onopen,
    opener = $bindable()
  }: {
    book: Audiobook;
    chapter: AudiobookChapter;
    expanded: boolean;
    onopen: () => void;
    opener?: HTMLButtonElement;
  } = $props();

  const source = appBook();
  const elapsed = $derived(source.position - chapter.start_ms);
</script>

<Pill
  bind:opener
  {expanded}
  {onopen}
  describeEnd
  padding="0 10px"
  label={m.player_open({ title: chapter.title, artist: book.title })}
  progress={elapsed / Math.max(1, chapter.end_ms - chapter.start_ms)}
  actionLabel={source.playing ? m.player_pause() : m.player_play()}
  actionIcon={source.playing ? 'pause' : 'play'}
  onaction={() => source.toggle()}
>
  {#snippet art()}
    <span class="mini"><Cover src={cover(book, 64)} seed={book.title} ratio="3 / 4" /></span>
  {/snippet}
  {#snippet text()}<strong>{chapter.title}</strong> · {book.title}{/snippet}
  {#snippet end()}
    <span class="num">
      {m.book_player_short({ n: chapter.idx + 1, total: book.chapter_count })}
    </span>
  {/snippet}
</Pill>

<style>
  .mini {
    width: 24px;
    flex: none;
  }

  .mini :global(.cover) {
    border-radius: 4px;
    box-shadow: inset 0 1px 0 var(--white-06);
  }

  .num {
    white-space: nowrap;
    font-size: var(--font-size-sm);
    color: var(--text-muted);
  }
</style>
