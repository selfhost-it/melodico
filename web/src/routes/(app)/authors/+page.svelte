<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { createQuery } from '@tanstack/svelte-query';
  import { onDestroy } from 'svelte';
  import { search } from '../../../lib/audiobooks/listen.svelte';
  import { booksEnabled, booksKey, catalogue } from '../../../lib/audiobooks/api';
  import { authorsQuery } from '../../../lib/authors/api';
  import AuthorCard from '../../../lib/authors/AuthorCard.svelte';
  import AuthorList from '../../../lib/authors/AuthorList.svelte';
  import {
    featured,
    genreCounts,
    matches,
    sortAuthors,
    toAuthors
  } from '../../../lib/authors/authors';
  import { readState, writeState, type AuthorsState } from '../../../lib/authors/state';
  import { formatHours, formatNumber } from '../../../lib/i18n/format';
  import { m } from '../../../lib/paraglide/messages';
  import ListToolbar from '../../../lib/shell/ListToolbar.svelte';
  import ListIntro from '../../../lib/shell/ListIntro.svelte';
  import ListPage from '../../../lib/shell/ListPage.svelte';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery } from '../../../lib/shell/session';

  const me = meQuery();
  const allowed = $derived(me.data?.libraries.includes('audiobooks') ?? false);
  const entries = authorsQuery(() => allowed);
  const books = createQuery(() => ({
    queryKey: [...booksKey, 'catalogue'],
    queryFn: ({ signal }) => catalogue(signal),
    enabled: booksEnabled(allowed)
  }));
  const query = $derived(readState(page.url.searchParams));
  const view = $derived(query.view ?? 'grid');
  const sorts = $derived([
    { key: 'name', label: m.authors_sort_name() },
    { key: 'heard', label: m.authors_sort_heard() },
    { key: 'added', label: m.authors_sort_added() }
  ] as const);

  function set(change: Partial<AuthorsState>) {
    const suffix = writeState({ ...query, ...change });
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, with its query
    void goto(resolve('/(app)/authors') + suffix, { reset: false });
  }

  const all = $derived(toAuthors(entries.data ?? [], books.data ?? []));
  const genres = $derived(genreCounts(all));
  const chosen = $derived(genres.find(([name]) => name === query.genre));
  const genre = $derived(chosen?.[0] ?? null);
  const words = $derived(search.value.trim());
  const top = $derived(genre || words ? [] : featured(all));
  const results = $derived(words ? all.filter((author) => matches(author, words)) : all);
  const shown = $derived(
    sortAuthors(genre ? results.filter((a) => a.genres.includes(genre)) : results, query.sort)
  );
  onDestroy(() => {
    search.value = '';
  });

  // Count each book once, including books without credits and those with coauthors.
  const ready = $derived(entries.data && books.data);
  const withPhoto = $derived(all.filter((a) => a.image).length);
  const duration = $derived(books.data?.reduce((sum, b) => sum + b.duration_ms, 0) ?? 0);
  const hours = $derived(formatHours(duration));
  const stats = $derived(
    ready
      ? [
          { label: m.nav_authors(), value: formatNumber(all.length) },
          { label: m.authors_with_photo(), value: formatNumber(withPhoto) },
          { label: m.book_books(), value: formatNumber(ready.length) },
          { label: m.authors_hours(), value: hours }
        ]
      : []
  );
  const facts = $derived(
    ready
      ? [
          m.authors_count({ count: all.length }),
          m.authors_with_photo_count({ count: formatNumber(withPhoto) }),
          m.authors_books_count({ count: ready.length }),
          m.hours_count({
            count: duration ? Math.max(1, Math.round(duration / 3_600_000)) : 0,
            hours
          })
        ].join(' · ')
      : ''
  );
</script>

{#if !allowed}
  <Page title={m.nav_authors()}><p>{m.api_forbidden_library()}</p></Page>
{:else}
  <ListPage
    title={m.nav_authors()}
    {facts}
    filter={chosen && {
      label: m.list_genre(),
      name: chosen[0],
      count: chosen[1],
      clear: m.list_genre_clear({ genre: chosen[0] })
    }}
    onclear={() => set({ genre: null })}
  >
    {#snippet controls()}
      <ListToolbar
        sorts={sorts.map(({ key, label }) => ({ value: key, label }))}
        sort={query.sort}
        onsort={(sort) => set({ sort })}
        sortLabel={m.authors_sort_label()}
        {view}
        onview={(view) => set({ view })}
        viewLabel={m.authors_view_label()}
      />
    {/snippet}
    {#snippet intro()}
      <ListIntro
        {stats}
        {genres}
        {genre}
        total={all.length}
        onpick={(genre) => set({ genre })}
        genreLabel={m.authors_genre_label()}
        allLabel={m.authors_genre_all()}
      />
    {/snippet}
    <PageState
      loading={entries.isPending || books.isPending}
      error={entries.isError || books.isError}
      empty={!all.length}
      onretry={() => {
        void entries.refetch();
        void books.refetch();
      }}
      emptyIcon="audiobook"
      emptyTitle={m.authors_empty_title()}
      emptyDescription={m.authors_empty_description()}
    >
      {#if top.length}
        <section aria-labelledby="featured-title">
          <h2 id="featured-title">{m.authors_featured()}</h2>
          <ul>
            {#each top as author, i (author.id)}
              <li><AuthorCard {author} rank={i + 1} /></li>
            {/each}
          </ul>
        </section>
      {/if}
      <section aria-labelledby="all-title">
        <div class="all-head">
          <h2 id="all-title">{genre ?? m.authors_all()}</h2>
          <span>{m.authors_count({ count: shown.length })}</span>
        </div>
        {#if !shown.length}
          <p role="status">{m.authors_search_empty()}</p>
        {:else}
          <AuthorList authors={shown} {view} byName={query.sort === 'name'} />
        {/if}
      </section>
    </PageState>
  </ListPage>
{/if}

<style>
  section + section {
    margin-top: var(--space-10);
  }

  h2 {
    margin: 0 0 var(--space-4);
    font-size: var(--font-size-h3);
    line-height: 1.05;
    overflow-wrap: anywhere;
  }

  ul {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--space-5);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  @media (max-width: 800px) {
    ul {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .all-head {
    display: flex;
    align-items: baseline;
    gap: var(--space-3);
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .all-head h2 {
    color: var(--text);
  }

  .all-head span {
    flex: none;
  }
</style>
