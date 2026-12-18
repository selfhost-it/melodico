<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { onDestroy } from 'svelte';
  import Chip from '../components/Chip.svelte';
  import { resumeQuery } from '../home/queries';
  import { formatHours } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import PageState from '../shell/PageState.svelte';
  import Segmented from '../smart/Segmented.svelte';
  import VirtualGrid from '../virtual/VirtualGrid.svelte';
  import { booksKey, getBook, recentBookmarks } from './api';
  import BookCard from './BookCard.svelte';
  import { clock } from './format';
  import Hero from './Hero.svelte';
  import { current, matches, selection, type Filter, type Sort } from './library';
  import { listen, search } from './listen.svelte';
  import { appBook } from './player.svelte';
  import type { Audiobook } from './types';

  let { books }: { books: Audiobook[] } = $props();
  const player = appBook();
  const resume = resumeQuery(() => !player.detail && books.length > 0);
  const id = $derived(
    player.detail?.book.id ??
      (resume.isPending ? undefined : current(books, resume.data?.items[0])?.id)
  );
  const detail = createQuery(() => ({
    queryKey: [...booksKey, id],
    queryFn: () => getBook(id!),
    enabled: !!id && !player.detail
  }));
  const shown = $derived(player.detail ?? (detail.isError ? undefined : detail.data));
  const recent = createQuery(() => recentBookmarks);
  const selected = $derived(player.detail?.book.id);
  const finished = $derived(!!player.detail && player.position >= player.detail.book.duration_ms);
  const liveBooks = $derived(
    selected
      ? books.map((b): Audiobook =>
          b.id === selected ? { ...b, status: finished ? 'finished' : 'in_progress' } : b
        )
      : books
  );
  const active = $derived(liveBooks.filter((b) => b.status === 'in_progress' && b.id !== id));
  const remaining = $derived(
    books.reduce((sum, b) => sum + Math.max(0, b.duration_ms - (b.progress?.position_ms ?? 0)), 0)
  );
  let sort = $state<Sort>('recent');
  let filter = $state<Filter>('all');
  const sorts = $derived<{ key: Sort; label: string }[]>([
    { key: 'recent', label: m.book_recent() },
    { key: 'title', label: m.albums_sort_title() },
    { key: 'author', label: m.book_author() },
    { key: 'duration', label: m.column_duration() }
  ]);
  const filters = $derived<[Filter, string][]>([
    ['all', m.book_all()],
    ['in_progress', m.book_progress()],
    ['not_started', m.book_new()],
    ['finished', m.book_done()],
    ['series', m.book_series()]
  ]);
  const visible = $derived(selection(liveBooks, search.value, filter, sort));
  const count = (f: Filter) => liveBooks.filter((b) => matches(b, f)).length;
  onDestroy(() => {
    search.value = '';
  });
</script>

<dl>
  {#each [[m.book_books(), books.length], [m.book_listening(), count('in_progress')], [m.book_done(), count('finished')], [m.book_hours(), formatHours(remaining)]] as stat (stat[0])}
    <div>
      <dt>{stat[0]}</dt>
      <dd class="num">{stat[1]}</dd>
    </div>
  {/each}
</dl>
{#if !search.value.trim()}
  {#if shown}
    {#key shown.book.id}<Hero detail={shown} />{/key}
  {:else if id}
    <PageState error={detail.isError} loading={detail.isPending} onretry={() => detail.refetch()}>
      <span aria-hidden="true"></span>
    </PageState>
  {/if}
  {#if active.length}
    <h2>{m.book_progress()}</h2>
    <div class="row">
      {#each active as book (book.id)}<BookCard {book} compact />{/each}
    </div>
  {/if}
  <h2>{m.book_recent_marks()}</h2>
  <div class="row">
    {#each recent.data ?? [] as mark (mark.id)}
      <button class="mark" type="button" onclick={() => listen(mark.book_id, mark.position_ms)}>
        <strong>{mark.book_title}</strong>
        <span>
          {m.book_chapter({ n: mark.chapter_idx + 1 })} · {clock(mark.position_ms)} · {mark.note ||
            m.book_blank()}
        </span>
      </button>
    {:else}
      <p>
        {recent.isError
          ? m.error_generic()
          : recent.isPending
            ? m.state_loading()
            : m.book_no_marks()}
      </p>
    {/each}
  </div>
{/if}
<div class="head">
  <h2>{m.nav_library()}</h2>
  <div class="sort">
    <Segmented label={m.book_sort()} options={sorts} value={sort} onpick={(key) => (sort = key)} />
  </div>
</div>
<div class="filters">
  {#each filters as [key, label] (key)}
    <Chip pressed={key === filter} count={count(key)} onclick={() => (filter = key)}>{label}</Chip>
  {/each}
</div>
{#if visible.length > 100}
  <div class="large">
    <VirtualGrid
      items={visible}
      label={m.nav_audiobooks()}
      minWidth={176}
      gap={22}
      rowGap={28}
      captionHeight={154}
    >
      {#snippet item(book, tabindex)}<BookCard {book} {tabindex} />{/snippet}
    </VirtualGrid>
  </div>
{:else}
  <div class="grid">
    {#each visible as book (book.id)}<BookCard {book} />
    {:else}<p role="status">{m.book_empty()}</p>{/each}
  </div>
{/if}

<style>
  dl,
  .head,
  .filters {
    display: flex;
    align-items: center;
    gap: clamp(12px, 3vw, 40px);
    flex-wrap: wrap;
  }
  dl {
    margin: 0 0 36px;
  }
  dl div {
    display: flex;
    flex-direction: column-reverse;
  }
  dt,
  p,
  .mark span {
    font-size: 13px;
    color: var(--text-muted);
  }
  dd {
    margin: 0;
    font: 700 26px var(--font-display);
  }
  h2 {
    font-size: 30px;
    margin: 36px 0 16px;
  }
  .row,
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(340px, 100%), 1fr));
    gap: 16px;
  }
  .grid {
    grid-template-columns: repeat(auto-fill, minmax(min(176px, 100%), 1fr));
    gap: 28px 22px;
  }
  p {
    grid-column: 1/-1;
    margin: 0;
  }
  .mark {
    background: var(--surface-raised);
    border: 1px solid var(--white-08);
    border-radius: 16px;
    font: inherit;
    color: var(--text);
    text-align: left;
    padding: 16px;
    cursor: pointer;
    display: grid;
    gap: 4px;
    overflow-wrap: anywhere;
  }
  .mark:hover {
    border-color: var(--accent);
  }
  .head {
    justify-content: space-between;
    margin: 36px 0 14px;
  }
  .head h2 {
    margin: 0;
  }
  .sort,
  .filters {
    max-width: 100%;
    padding: 4px;
    overflow-x: auto;
    white-space: nowrap;
  }
  .filters {
    gap: 8px;
    flex-wrap: nowrap;
    margin: 0 0 16px;
  }
  .large {
    height: 80vh;
  }
  @media (max-width: 500px) {
    .grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 20px 12px;
    }
  }
</style>
