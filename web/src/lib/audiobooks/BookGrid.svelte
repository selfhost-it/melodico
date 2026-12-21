<script lang="ts">
  import { bookSizes, coverColumns, type CoverSize } from '../components/cover';
  import { m } from '../paraglide/messages';
  import VirtualGrid from '../virtual/VirtualGrid.svelte';
  import BookCard from './BookCard.svelte';
  import type { RestoreFocus } from './menu';
  import type { Audiobook } from './types';

  let {
    books,
    size,
    restore,
    active = $bindable(0)
  }: {
    books: Audiobook[];
    size: CoverSize;
    restore: RestoreFocus;
    active?: number;
  } = $props();
  let grid: { focusItem(index: number, align?: 'start' | 'auto'): Promise<void> } | undefined =
    $state();
  export function focusItem(index: number, align?: 'start' | 'auto') {
    return grid?.focusItem(index, align);
  }
</script>

<VirtualGrid
  bind:this={grid}
  bind:active
  items={books}
  label={m.nav_audiobooks()}
  aspect={1.4}
  columns={(width, gap) => coverColumns(width, size, gap, bookSizes)}
  captionHeight={53}
>
  {#snippet item(book, tabindex)}
    {#key book.id}
      <BookCard {book} {tabindex} {restore} />
    {/key}
  {/snippet}
</VirtualGrid>
