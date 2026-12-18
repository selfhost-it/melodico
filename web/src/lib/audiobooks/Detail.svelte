<script lang="ts">
  import { resolve } from '$app/paths';
  import { createQuery } from '@tanstack/svelte-query';
  import Icon from '../components/Icon.svelte';
  import { routePath, namesOf } from '../folders/folders';
  import { m } from '../paraglide/messages';
  import PageState from '../shell/PageState.svelte';
  import { bookmarks } from './api';
  import BookHeader from './BookHeader.svelte';
  import Chapters from './Chapters.svelte';
  import { count, duration } from './format';
  import Marks from './Marks.svelte';
  import Shelves from './Shelves.svelte';
  import type { AudiobookDetail } from './types';

  let { detail }: { detail: AudiobookDetail } = $props();
  const book = $derived(detail.book);
  let boxHeight = $state(0);
  let filesHeight = $state(0);
  const marks = createQuery(() => bookmarks(book.id));
</script>

<svelte:head><title>{m.page_title({ page: book.title })}</title></svelte:head>
<div class="detail">
  <BookHeader {detail} />
  {#if book.description}<p>{book.description}</p>{/if}
  <div class="layout">
    <section>
      <div class="heading">
        <h2>{m.book_chapters()}</h2>
        <span>{count(book)} · {duration(book.duration_ms)}</span>
      </div>
      <Chapters {detail} />
    </section>
    <div class="side">
      <section aria-label={m.book_marks()}>
        <div class="heading">
          <h2>{m.book_marks()}</h2>
          <span>{marks.data?.length ?? 0}</span>
        </div>
        <PageState error={marks.isError} loading={marks.isPending} onretry={() => marks.refetch()}>
          {#if marks.data}<Marks {detail} marks={marks.data} editable />{/if}
        </PageState>
      </section>
      <section>
        <h2>{m.book_files()}</h2>
        <dl>
          {#if book.format_summary}<dt>{m.album_format()}</dt>
            <dd>{book.format_summary}</dd>{/if}
          <dt>{m.book_files()}</dt>
          <dd>
            <!-- WebKit needs a tab stop to scroll the list. Keep the volume shortcuts off its arrows. -->
            <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
            <div
              class="files"
              role="region"
              aria-label={m.book_files()}
              bind:clientHeight={boxHeight}
              tabindex={filesHeight > boxHeight ? 0 : undefined}
              onkeydown={(event) => {
                if (event.key === 'ArrowUp' || event.key === 'ArrowDown') event.stopPropagation();
              }}
            >
              <div bind:clientHeight={filesHeight}>
                {#each detail.files as file (file.id)}<div>{file.name}</div>{/each}
              </div>
            </div>
          </dd>
          <dt>{m.column_duration()}</dt>
          <dd>{duration(book.duration_ms)}</dd>
          <dt>{m.album_folder()}</dt>
          <dd class="mono">/{detail.folder}</dd>
        </dl>
        <a
          href={resolve('/(app)/folders/[...path]?library=audiobooks', {
            path: routePath(namesOf(detail.folder))
          })}
        >
          <Icon name="folder" size={16} />{m.book_folder()}
        </a>
      </section>
    </div>
  </div>
  <Shelves {book} />
</div>

<style>
  .detail {
    display: flex;
    flex-direction: column;
    gap: 32px;
    overflow-wrap: anywhere;
  }
  .layout,
  .heading,
  a {
    display: flex;
    gap: 24px;
    flex-wrap: wrap;
  }
  .layout > section {
    flex: 2 1 540px;
    min-width: 0;
  }
  .heading {
    justify-content: space-between;
    align-items: center;
    margin-bottom: 12px;
    gap: 8px;
  }
  h2,
  p {
    margin: 0;
  }
  h2 {
    font-size: 28px;
  }
  span,
  dt {
    color: var(--text-muted);
    font-size: 13px;
  }
  .side {
    flex: 1 1 300px;
    min-width: 0;
  }
  .side section {
    border: 1px solid var(--white-08);
    border-radius: 20px;
    padding: 20px;
    background: var(--surface-raised);
    margin-bottom: 16px;
  }
  .side h2 {
    font-size: 20px;
  }
  dl {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 10px 14px;
    font-size: 13px;
  }
  dd {
    margin: 0;
  }
  .files {
    max-height: 180px;
    overflow: auto;
  }
  a {
    align-items: center;
    gap: 10px;
    min-height: 44px;
  }
  a:hover {
    text-decoration: underline;
  }
  @media (max-width: 500px) {
    .side section {
      padding: 14px;
    }
  }
</style>
