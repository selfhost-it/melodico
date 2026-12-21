<script lang="ts">
  import FactList from '../components/FactList.svelte';
  import { m } from '../paraglide/messages';
  import { duration, series } from './format';
  import type { Audiobook } from './types';

  let { book }: { book: Audiobook } = $props();
</script>

<FactList
  id="book-details"
  facts={[
    [m.album_format(), book.format_summary],
    [m.album_total_length(), duration(book.duration_ms)],
    [m.book_chapters(), book.chapter_count],
    [m.book_narrator(), book.narrators.join(', ')],
    [m.albums_sort_year(), book.year],
    [m.tag_genre(), book.genre],
    [m.book_series(), book.series && series(book)]
  ]}
/>
