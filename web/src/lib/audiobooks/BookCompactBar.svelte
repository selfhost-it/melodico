<script lang="ts">
  import Cover from '../components/Cover.svelte';
  import { m } from '../paraglide/messages';
  import DetailBar from '../shell/DetailBar.svelte';
  import BookActions from './BookActions.svelte';
  import { cover, percent } from './format';
  import { stateOf } from './listen.svelte';
  import type { AudiobookDetail } from './types';

  let {
    detail,
    watch,
    shown = $bindable(false)
  }: {
    detail: AudiobookDetail;
    watch: HTMLElement | undefined;
    shown?: boolean;
  } = $props();
  const book = $derived(detail.book);
  const playback = $derived(stateOf(book));
  const progress = $derived(percent(book, playback.position));
  const subtitle = $derived(
    [
      book.chapter_count > 1 ? m.book_of({ n: playback.idx + 1, count: book.chapter_count }) : null,
      progress + '%'
    ]
      .filter(Boolean)
      .join(' · ')
  );
</script>

<DetailBar {watch} bind:shown title={book.title} {subtitle}>
  {#snippet image()}
    <div class="cover"><Cover seed={book.title} src={cover(book, 64)} ratio="5 / 7" /></div>
  {/snippet}
  <BookActions {detail} compact />
  <span aria-hidden="true" style:width="{progress}%"></span>
</DetailBar>

<style>
  .cover {
    width: 32px;
    --radius-xl: 5px;
  }
  span {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 2px;
    background: var(--accent);
  }
</style>
