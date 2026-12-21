<script lang="ts">
  import { openAuthorMetadata } from '../openlibrary/panel';
  import NowBadge from '../albums/NowBadge.svelte';
  import FeaturedCard from '../components/FeaturedCard.svelte';
  import PortraitCard from '../components/PortraitCard.svelte';
  import { formatDuration } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import AuthorPortrait from './AuthorPortrait.svelte';
  import type { Author } from './authors';
  import { authorHref, playback } from './playback';

  let {
    author,
    metadata = false,
    letter,
    rank,
    tabindex
  }: {
    author: Author;
    metadata?: boolean;
    letter?: string;
    rank?: number;
    tabindex?: number;
  } = $props();

  const { selected, ...play } = $derived(playback(author));
  const href = $derived(authorHref(author.id));
  const books = $derived(m.authors_books_count({ count: author.books.length }));
</script>

{#if rank}
  <FeaturedCard
    {href}
    name={author.name}
    eyebrow={[m.authors_rank({ rank }), ...author.genres].join(' · ')}
    subtitle="{m.authors_listened({ time: formatDuration(author.listenedMs / 1000) })} · {books}"
    {...play}
  >
    {#snippet picture()}
      <AuthorPortrait {author} size={512} featured />
    {/snippet}
  </FeaturedCard>
{:else}
  <PortraitCard
    {href}
    {letter}
    {tabindex}
    name={author.name}
    subtitle={[...author.genres, books].join(' · ')}
    {...play}
  >
    {#snippet picture()}<AuthorPortrait {author} />{/snippet}
    {#snippet action()}
      {#if metadata && !author.image}
        <button
          type="button"
          class="img-add"
          aria-label={m.openlibrary_author_find_for({ name: author.name })}
          {tabindex}
          onclick={(event) =>
            openAuthorMetadata(
              author.id,
              author.tag_name,
              event.currentTarget.closest('article')?.querySelector('a') ?? undefined
            )}
        >
          {m.openlibrary_author_find()}
        </button>
      {/if}
    {/snippet}
    {#snippet badge()}
      {#if selected}<NowBadge playing={play.playing} />{/if}
    {/snippet}
  </PortraitCard>
{/if}

<style>
  .img-add {
    position: absolute;
    z-index: 2;
    left: 10px;
    bottom: 10px;
    height: 32px;
    max-width: calc(100% - 70px);
    padding: 0 10px;
    border: 1px solid var(--white-18);
    border-radius: var(--radius-full);
    background: rgba(11, 11, 15, 0.6);
    color: var(--text);
    font: inherit;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
  }
</style>
