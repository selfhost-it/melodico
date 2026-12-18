<script lang="ts">
  import { resolve } from '$app/paths';
  import { createQuery } from '@tanstack/svelte-query';
  import Shelf from '../home/Shelf.svelte';
  import { m } from '../paraglide/messages';
  import { booksKey, catalogue } from './api';
  import BookCard from './BookCard.svelte';
  import { otherNarrations } from './library';
  import type { Audiobook } from './types';

  let { book }: { book: Audiobook } = $props();
  const books = createQuery(() => ({
    queryKey: [...booksKey, 'catalogue'],
    queryFn: ({ signal }) => catalogue(signal),
    enabled: !!book.series || !!book.authors.length || !!book.narrators.length,
    staleTime: 30000
  }));
  const others = $derived(books.data?.filter((o) => o.id !== book.id) ?? []);
  const shelves = $derived([
    ...(book.series
      ? [
          {
            title: m.book_by_series({ name: book.series }),
            items: others
              .filter((o) => o.series === book.series)
              .sort((a, b) => (a.series_index ?? 0) - (b.series_index ?? 0))
          }
        ]
      : []),
    ...[...new Set(book.authors)].map((name) => ({
      title: m.book_by_author({ name }),
      items: others.filter(
        (o) => o.authors.includes(name) && (!book.series || o.series !== book.series)
      )
    })),
    ...[...new Set(book.narrators)].map((name) => ({
      title: m.book_by_narrator({ name }),
      items: otherNarrations(book, others, name)
    }))
  ]);
</script>

{#each shelves as shelf (shelf.title)}
  {#if shelf.items.length}
    <Shelf title={shelf.title} href={resolve('/(app)/audiobooks')} more={m.nav_audiobooks()}>
      {#each shelf.items.slice(0, 5) as other (other.id)}<li><BookCard book={other} /></li>{/each}
    </Shelf>
  {/if}
{/each}

<style>
  li {
    min-width: 0;
  }
</style>
