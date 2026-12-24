<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { createQuery } from '@tanstack/svelte-query';
  import { onDestroy, tick } from 'svelte';
  import { catalogue, booksEnabled, booksKey } from '../../../lib/audiobooks/api';
  import BookMenu from '../../../lib/audiobooks/BookMenu.svelte';
  import BookTable from '../../../lib/audiobooks/BookTable.svelte';
  import BookGrid from '../../../lib/audiobooks/BookGrid.svelte';
  import { counts, summary, titleKey, selection } from '../../../lib/audiobooks/library';
  import { search } from '../../../lib/audiobooks/listen.svelte';
  import { appBook } from '../../../lib/audiobooks/player.svelte';
  import {
    filters,
    sorts,
    readState,
    writeState,
    type BooksState
  } from '../../../lib/audiobooks/state';
  import type { Audiobook } from '../../../lib/audiobooks/types';
  import { formatHours, formatNumber } from '../../../lib/i18n/format';
  import { m } from '../../../lib/paraglide/messages';
  import ListFilters from '../../../lib/shell/ListFilters.svelte';
  import ListPage from '../../../lib/shell/ListPage.svelte';
  import ListSummary from '../../../lib/shell/ListSummary.svelte';
  import ListToolbar from '../../../lib/shell/ListToolbar.svelte';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery, prefsQuery, savePrefs } from '../../../lib/shell/session';
  import AlphabetIndex from '../../../lib/virtual/AlphabetIndex.svelte';
  import { focusedIndex } from '../../../lib/virtual/keys';
  import { firstIndexByLetter, letterOf } from '../../../lib/virtual/letters';

  const me = meQuery();
  const prefs = prefsQuery();
  const allowed = $derived(me.data?.libraries.includes('audiobooks') ?? false);
  const books = createQuery(() => ({
    queryKey: [...booksKey, 'catalogue'],
    queryFn: ({ signal }) => catalogue(signal),
    enabled: booksEnabled(allowed)
  }));
  const query = $derived(readState(page.url.searchParams));
  const view = $derived(query.view ?? prefs.data?.book_view ?? 'grid');
  const size = $derived(prefs.data?.cover_size ?? 'medium');
  function set(change: Partial<BooksState>) {
    const params = writeState({ ...query, ...change });
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved with the new query
    return goto(resolve('/(app)/audiobooks') + params, { reset: false });
  }
  onDestroy(() => {
    search.value = '';
  });

  const player = appBook();
  const selected = $derived(player.detail?.book.id);
  // Only a change of book or status reorders the list. Cards follow the position independently.
  const finished = $derived(!!player.detail && player.position >= player.detail.book.duration_ms);
  const all = $derived(books.data ?? []);
  const live = $derived(
    selected === undefined
      ? all
      : all.map((book): Audiobook =>
          book.id === selected ? { ...book, status: finished ? 'finished' : 'in_progress' } : book
        )
  );
  const visible = $derived(selection(live, search.value, query.filter, query.sort, selected));
  const totals = $derived(summary(all));
  const facts = $derived(
    [
      m.books_count({ count: totals.books }),
      m.book_chapters_count({ count: totals.chapters }),
      m.hours_count({
        count: Math.max(1, Math.round(totals.duration / 3600000)),
        hours: formatHours(totals.duration)
      }),
      m.authors_count({ count: totals.authors })
    ].join(' · ')
  );
  const count = $derived(counts(live));
  const labels = $derived({
    all: m.book_all(),
    in_progress: m.book_progress(),
    not_started: m.book_new(),
    finished: m.book_done(),
    series: m.book_series()
  });
  const sortLabels = $derived({
    added: m.albums_sort_added(),
    played: m.book_sort_played(),
    title: m.albums_sort_title(),
    author: m.book_author(),
    duration: m.column_duration()
  });
  const name = $derived(labels[query.filter]);

  const names = $derived(visible.map((book) => titleKey(book.title)));
  const first = $derived(firstIndexByLetter(names));
  let active = $state(0);
  let box = $state<HTMLDivElement>();
  let table: { focusRow(index: number, align?: 'auto'): Promise<void> | undefined } | undefined =
    $state();
  let grid: { focusItem(index: number, align?: 'auto'): Promise<void> | undefined } | undefined =
    $state();
  const menuButton = 'button[aria-haspopup="menu"]';
  const buttons = [menuButton, 'button[aria-pressed]', 'button.play', 'button'];
  const titleLink = 'a:not([aria-hidden], [data-author])';

  // Follow keyboard navigation while the action is pending. A grid slot loses its
  // focused card on reorder, while a table row keeps its DOM but changes books.
  function restore(id: number) {
    const list = box;
    let control = view === 'list' ? titleLink : menuButton;
    function track(event: FocusEvent) {
      const index = focusedIndex(event);
      const book = index === null ? undefined : visible[index];
      if (!book || !(event.target instanceof Element)) return;
      id = book.id;
      const target = event.target;
      const author = target.getAttribute('data-author');
      control = author
        ? `a[data-author="${CSS.escape(author)}"]`
        : (buttons.find((selector) => target.matches(selector)) ?? titleLink);
    }
    list?.addEventListener('focusin', track);
    return () => {
      list?.removeEventListener('focusin', track);
      if (list === box) void focusAfterAction(id, control);
    };
  }

  async function focusAfterAction(id: number, control: string) {
    await tick();
    // Bits UI can leave the closing context menu in the DOM during its exit animation.
    if (!box || document.querySelector('[role="menu"]:not([data-state="closed"])')) return;
    const index = visible.findIndex((book) => book.id === id);
    if (index < 0) return;
    const slot = `[data-index="${index}"]`;
    const focused = document.activeElement;
    if (focused && focused !== document.body) {
      if (!box.contains(focused) || focused.closest(slot)) return;
    }
    if (view === 'list') await table?.focusRow(index, 'auto');
    else await grid?.focusItem(index, 'auto');
    // Focusing the card mounts its tools.
    await tick();
    box?.querySelector<HTMLElement>(`${slot} ${control}`)?.focus();
  }

  async function pick(_index: number, letter: string) {
    if (query.sort !== 'title') await set({ sort: 'title' });
    await tick();
    const index = first.get(letter);
    if (index !== undefined) {
      if (view === 'list') await table?.focusRow(index);
      else await grid?.focusItem(index);
    }
  }
</script>

{#if !allowed}
  <Page title={m.nav_audiobooks()}><p>{m.api_forbidden_library()}</p></Page>
{:else}
  <ListPage
    title={m.nav_audiobooks()}
    {facts}
    filter={query.filter === 'all'
      ? undefined
      : {
          label: m.book_status(),
          name,
          count: count[query.filter],
          clear: m.book_filter_clear({ name })
        }}
    onclear={() => void set({ filter: 'all' })}
  >
    {#snippet controls()}
      <ListToolbar
        sorts={sorts.map((value) => ({ value, label: sortLabels[value] }))}
        sort={query.sort}
        {view}
        {size}
        onsort={(sort) => void set({ sort })}
        onview={(view) => {
          void set({ view });
          void savePrefs({ book_view: view });
        }}
        onsize={(cover_size) => void savePrefs({ cover_size })}
      />
    {/snippet}
    {#snippet intro()}
      {#if books.data}
        <div class="overview">
          <ListSummary
            label={m.book_summary()}
            facts={[
              [m.nav_audiobooks(), formatNumber(totals.books)],
              [m.book_chapters(), formatNumber(totals.chapters)],
              [m.book_summary_hours(), formatHours(totals.duration)],
              [m.book_summary_authors(), formatNumber(totals.authors)]
            ]}
          />
          <ListFilters
            label={m.book_filters()}
            items={filters.map((key) => ({ key, label: labels[key], count: count[key] }))}
            selected={query.filter}
            onpick={(filter) => void set({ filter })}
          />
        </div>
      {/if}
    {/snippet}
    <PageState
      error={books.isError}
      loading={books.isPending}
      onretry={() => books.refetch()}
      empty={all.length === 0}
      emptyIcon="audiobook"
      emptyTitle={m.book_empty_title()}
      emptyDescription={m.book_empty_description()}
    >
      {#if visible.length === 0}<p role="status">{m.book_empty()}</p>
      {:else}
        <div class="body">
          <div class="box" bind:this={box}>
            <BookMenu books={visible} {restore} me={me.data}>
              {#if view === 'list'}
                <BookTable bind:this={table} bind:active books={visible} />
              {:else}
                <BookGrid bind:this={grid} bind:active books={visible} {restore} {size} />
              {/if}
            </BookMenu>
          </div>
          <AlphabetIndex
            {first}
            current={query.sort === 'title' && names[active] !== undefined
              ? letterOf(names[active])
              : undefined}
            label={m.albums_index()}
            emptyLabel={m.book_index_empty()}
            onpick={pick}
          />
        </div>
      {/if}
    </PageState>
  </ListPage>
{/if}

<style>
  .overview {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .body {
    display: flex;
    gap: var(--space-6);
    align-items: flex-start;
  }

  .box {
    flex: 1;
    min-width: 0;
  }

  @media (max-width: 800px) {
    .body {
      gap: var(--space-2);
    }
  }
</style>
