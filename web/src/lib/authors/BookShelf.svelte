<script lang="ts">
  import BookCard from '../audiobooks/BookCard.svelte';
  import type { Audiobook } from '../audiobooks/types';
  import { m } from '../paraglide/messages';

  let { title, books, done }: { title: string; books: Audiobook[]; done?: number } = $props();
  const id = $props.id();
  const count = $derived(books.length);
</script>

<section aria-labelledby={id}>
  <div>
    <h2 {id}>{title}</h2>
    {#if done !== undefined}
      <span>
        {m.book_series()} · {m.authors_books_count({ count })} · {done === count
          ? m.author_series_all_done()
          : m.author_series_done({ done, count })}
      </span>
    {/if}
  </div>
  <ul>
    {#each books as book (book.id)}
      <li><BookCard {book} authorShelf volume={done !== undefined} /></li>
    {/each}
  </ul>
</section>

<style>
  div {
    display: flex;
    align-items: baseline;
    gap: 4px 12px;
    flex-wrap: wrap;
  }
  span {
    font-size: 14px;
    color: var(--text-muted);
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 16px 0 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(176px, 100%), 1fr));
    gap: 28px 24px;
  }
  li {
    min-width: 0;
  }
</style>
