<script lang="ts">
  import { canEditCatalog } from '../../../../lib/users/rights';
  import { afterNavigate } from '$app/navigation';
  import { page } from '$app/state';
  import { createQuery } from '@tanstack/svelte-query';
  import { tick } from 'svelte';
  import { ApiError } from '../../../../lib/api';
  import { bookSelection } from '../../../../lib/audiobooks/api';
  import { duration } from '../../../../lib/audiobooks/format';
  import { authorQuery, similarQuery } from '../../../../lib/authors/api';
  import { authorStats, narrators, otherBooks, seriesGroups } from '../../../../lib/authors/author';
  import { toAuthors } from '../../../../lib/authors/authors';
  import AuthorHero from '../../../../lib/authors/AuthorHero.svelte';
  import AuthorBio from '../../../../lib/authors/AuthorBio.svelte';
  import BookShelf from '../../../../lib/authors/BookShelf.svelte';
  import SimilarAuthors from '../../../../lib/authors/SimilarAuthors.svelte';
  import EmptyState from '../../../../lib/components/EmptyState.svelte';
  import StatCards from '../../../../lib/components/StatCards.svelte';
  import { m } from '../../../../lib/paraglide/messages';
  import Page from '../../../../lib/shell/Page.svelte';
  import PageState from '../../../../lib/shell/PageState.svelte';
  import { searchable } from '../../../../lib/openlibrary/openlibrary';
  import { meQuery, serverQuery } from '../../../../lib/shell/session';

  const id = $derived(Number(page.params.id));
  const valid = $derived(Number.isSafeInteger(id) && id > 0);
  const me = meQuery();
  const server = serverQuery();
  const metadata = $derived(searchable(me.data, server.data?.features));
  const allowed = $derived(me.data?.libraries.includes('audiobooks') ?? false);
  const enabled = () => valid && allowed;
  const detail = authorQuery(() => id, enabled);
  const similar = similarQuery(() => id, enabled);
  const books = createQuery(() => bookSelection({ author: id }, enabled()));
  const entry = $derived(detail.data && toAuthors([detail.data], books.data ?? [])[0]);
  const author = $derived(entry && detail.data && { ...entry, ...detail.data });
  const missing = $derived(
    !valid ||
      (detail.error instanceof ApiError && detail.error.status === 404) ||
      (!!books.data && !entry && !!detail.data)
  );
  // Track each query's status on the first render, whichever response arrives first.
  const queries = [detail, similar, books];
  const loading = $derived(queries.map((query) => query.isPending).some(Boolean));
  const error = $derived(queries.map((query) => query.isError).some(Boolean));
  const groups = $derived(seriesGroups(author?.books ?? []));
  const others = $derived(otherBooks(author?.books ?? []));
  const stats = $derived.by(() => {
    if (!author) return [];
    const { finished, total, listenedMs, leftMs } = authorStats(author.books);
    const readers = narrators(author.books, [author.name, author.tag_name]);
    return [
      {
        label: m.author_books_finished(),
        value: m.author_finished_of({ done: finished, count: total })
      },
      { label: m.author_hours_listened(), value: duration(listenedMs) },
      { label: m.author_hours_left(), value: duration(leftMs) },
      {
        label: m.author_narrated_by(),
        value: readers === 'self' ? m.author_self() : readers.join(', ') || '—'
      }
    ];
  });
  let focusHeading = $state(false);
  afterNavigate(({ type }) => (focusHeading = type !== 'enter'));
  $effect(() => {
    if (!author || !focusHeading || loading || error) return;
    focusHeading = false;
    void tick().then(() => {
      if (document.activeElement === document.body)
        document.querySelector<HTMLElement>('h1.page-title')?.focus();
    });
  });
</script>

<svelte:head>
  {#if allowed && !missing}<title>{m.page_title({ page: author?.name ?? m.page_author() })}</title
    >{/if}
</svelte:head>

{#if !allowed}
  <Page title={m.page_author()}><p>{m.api_forbidden_library()}</p></Page>
{:else if missing}
  <Page title={m.page_author()}>
    <EmptyState
      icon="user"
      title={m.author_not_found_title()}
      description={m.author_not_found_description()}
    />
  </Page>
{:else}
  <PageState
    {loading}
    {error}
    onretry={() => {
      void detail.refetch();
      void similar.refetch();
      void books.refetch();
    }}
  >
    {#if author}
      <div class="author">
        {#key author.id}<AuthorHero
            {author}
            {metadata}
            editable={canEditCatalog(me.data, 'audiobooks')}
          />{/key}
        <StatCards label={m.author_stats()} {stats} />
        {#key author.id}<AuthorBio {author} {metadata} />{/key}
        {#each groups as group (group.name)}
          <BookShelf title={group.name} books={group.books} done={group.done} />
        {/each}
        {#if others.length}
          <BookShelf
            title={groups.length ? m.author_other_books() : m.author_books()}
            books={others}
          />
        {/if}
        <SimilarAuthors {author} matches={similar.data ?? []} />
      </div>
    {/if}
  </PageState>
{/if}

<style>
  .author :global(section) {
    margin-bottom: var(--space-10);
  }
  .author :global(section h2) {
    margin: 0;
    font-size: var(--font-size-h3);
    line-height: 1.05;
    overflow-wrap: anywhere;
  }
</style>
