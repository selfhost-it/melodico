<script lang="ts">
  import { resolve } from '$app/paths';
  import { createQuery } from '@tanstack/svelte-query';
  import { onMount } from 'svelte';
  import { m } from '../paraglide/messages';
  import { booksKey, catalogue } from './api';
  import BookCard from './BookCard.svelte';
  import { moreByAuthor, seriesOf } from './library';
  import type { Audiobook } from './types';

  let { book }: { book: Audiobook } = $props();
  const books = createQuery(() => ({
    queryKey: [...booksKey, 'catalogue'],
    queryFn: ({ signal }) => catalogue(signal),
    enabled: !!book.series || !!book.authors.length,
    staleTime: 30000
  }));
  const volumes = $derived(seriesOf(book, books.data ?? [book]));
  const others = $derived(moreByAuthor(book, books.data ?? []));
  onMount(() => {
    if (location.hash === '#serie') document.getElementById('serie')?.scrollIntoView();
  });
</script>

{#if book.series}
  <section id="serie" aria-labelledby="book-series">
    <div>
      <h2 id="book-series">{book.series}</h2>
      <span>{m.book_series_count({ count: volumes.length })}</span>
    </div>
    <ul>
      {#each volumes as volume (volume.id)}
        <li><BookCard book={volume} volume thisBook={volume.id === book.id} /></li>
      {/each}
    </ul>
  </section>
{/if}
{#if others.length}
  <section aria-labelledby="book-others">
    <h2 id="book-others">
      <a href={resolve('/(app)/authors/[id]', { id: String(book.author_ids[0]) })}>
        {m.book_by_author({ name: book.authors[0] })}
      </a>
    </h2>
    <ul>
      {#each others as other (other.id)}
        <li><BookCard book={other} play={false} /></li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  section {
    scroll-margin-top: calc(var(--topbar-height) + 80px);
  }
  div {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    align-items: baseline;
  }
  h2 {
    margin: 0;
    overflow-wrap: anywhere;
    font: 700 30px/1 var(--font-display);
    letter-spacing: var(--tracking-display);
  }
  span {
    font-size: 13px;
    color: var(--text-muted);
  }
  ul {
    list-style: none;
    margin: 16px 0 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(176px, 100%), 1fr));
    gap: 32px 24px;
  }
  li {
    min-width: 0;
  }
</style>
