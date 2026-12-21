<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import Tabs from '../components/Tabs.svelte';
  import { m } from '../paraglide/messages';
  import PageState from '../shell/PageState.svelte';
  import { addBookmark, bookmarks } from './api';
  import BookCompactBar from './BookCompactBar.svelte';
  import BookHero from './BookHero.svelte';
  import BookMarks from './BookMarks.svelte';
  import Chapters from './Chapters.svelte';
  import { chapterSummary } from './chapters';
  import { stateOf } from './listen.svelte';
  import BookDetails from './BookDetails.svelte';
  import BookShelf from './BookShelf.svelte';
  import type { AudiobookDetail } from './types';

  let { detail }: { detail: AudiobookDetail } = $props();
  const book = $derived(detail.book);
  const marks = createQuery(() => bookmarks(book.id));
  let header = $state<HTMLElement>();
  let contents: HTMLElement;
  let compact = $state(false);
  let saving = $state(false);

  async function saveBookmark() {
    if (saving) return;
    saving = true;
    try {
      await addBookmark(detail, stateOf(book).position);
    } finally {
      saving = false;
    }
  }

  const tabs = $derived([
    { value: 'chapters', label: m.book_chapters(), count: book.chapter_count },
    { value: 'marks', label: m.book_marks(), count: marks.data?.length ?? 0 }
  ]);
  // A direct link may arrive before the book query has mounted the target.
  onMount(() => {
    if (location.hash === '#capitoli') contents.scrollIntoView();
  });
</script>

<svelte:head><title>{m.page_title({ page: book.title })}</title></svelte:head>
<div class="detail">
  <BookCompactBar {detail} watch={header} bind:shown={compact} />
  <div bind:this={header}><BookHero {detail} /></div>
  <section id="capitoli" bind:this={contents} aria-label={m.book_chapters_marks()}>
    <Tabs {tabs} label={m.book_contents()} variant="title" {compact}>
      {#snippet trailing(value)}
        {#if value === 'chapters'}
          <span class="summary">{chapterSummary(detail)}</span>
        {:else}
          <button
            type="button"
            class="btn new-mark"
            aria-label={m.book_new_mark()}
            disabled={saving}
            onclick={saveBookmark}
          >
            <Icon name="bookmark" size={18} /><span>{m.book_new_mark()}</span>
          </button>
        {/if}
      {/snippet}
      {#snippet panel(value)}
        {#if value === 'chapters'}
          <Chapters {detail} />
        {:else}
          <PageState
            error={marks.isError}
            loading={marks.isPending}
            onretry={() => marks.refetch()}
          >
            {#if marks.data}<BookMarks {detail} marks={marks.data} />{/if}
          </PageState>
        {/if}
      {/snippet}
    </Tabs>
  </section>
  <div class="shelves"><BookDetails {book} /><BookShelf {book} /></div>
</div>

<style>
  .detail {
    overflow-wrap: anywhere;
  }
  section {
    margin-top: 36px;
    scroll-margin-top: calc(var(--topbar-height) + 64px);
    --covered: calc(var(--topbar-height) + 112px);
  }
  .summary {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    padding-bottom: 2px;
    font-size: 13px;
    color: var(--text-muted);
  }
  .new-mark {
    min-height: 40px;
    padding: 0 16px;
    font-size: 13px;
    border-color: var(--white-18);
    color: var(--text-2);
  }
  .new-mark:hover {
    background: var(--white-08);
  }
  @media (max-width: 700px) {
    .new-mark {
      width: 40px;
      padding: 0;
      flex: none;
    }
    .new-mark span {
      display: none;
    }
  }
  .shelves {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 32px;
    margin-top: 36px;
  }
  @media (max-width: 600px) {
    .summary {
      display: none;
    }
  }
</style>
