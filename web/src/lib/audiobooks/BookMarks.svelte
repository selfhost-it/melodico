<script lang="ts">
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { deleteBookmark } from './api';
  import BookmarkDialog from './BookmarkDialog.svelte';
  import { chapterTitle } from './chapters';
  import { bookmarkTime } from './format';
  import { appBook } from './player.svelte';
  import type { AudiobookBookmark, AudiobookDetail } from './types';

  let { detail, marks }: { detail: AudiobookDetail; marks: AudiobookBookmark[] } = $props();
</script>

{#if marks.length}
  <div role="list">
    {#each marks as mark (mark.id)}
      {@const chapter = detail.chapters[mark.chapter_idx]}
      <div role="listitem" class="row">
        <button type="button" class="go" onclick={() => appBook().play(detail, mark.position_ms)}>
          <span class="icon"><Icon name="bookmark" size={18} /></span>
          <strong class="num">{m.book_mark_at(bookmarkTime(detail, mark))}</strong>
          <span class="text">
            <span class:blank={!mark.note}>{mark.note || m.book_blank()}</span>
            <small>
              {chapter && detail.chapters.length > 1 ? chapterTitle(chapter) : m.book_whole()}
            </small>
          </span>
        </button>
        <div class="edit"><BookmarkDialog {detail} {mark} /></div>
        <Button
          variant="icon"
          icon="trash"
          label={m.book_delete()}
          onclick={() => deleteBookmark(detail.book.id, mark.id)}
        />
      </div>
    {/each}
  </div>
{:else}
  <p>{m.book_no_marks_book()}</p>
{/if}

<style>
  p,
  [role='list'] {
    border-top: 1px solid rgba(255, 255, 255, 0.1);
  }
  p {
    margin: 0;
    padding: 20px 12px;
  }
  p,
  .blank {
    color: var(--text-muted);
  }
  .row {
    display: grid;
    grid-template-columns: 44px 120px minmax(0, 1fr) 44px;
    align-items: center;
    gap: 12px;
    min-height: 60px;
    padding: 0 12px;
    border-radius: 10px;
  }
  .row:hover,
  .row:focus-within {
    background: var(--white-04);
  }
  .go {
    display: grid;
    grid-column: 1/4;
    grid-row: 1;
    grid-template-columns: subgrid;
    align-items: center;
    min-height: 60px;
    padding: 0;
    background: transparent;
    border: none;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .icon {
    display: grid;
    place-items: center;
    color: var(--accent);
  }
  strong {
    font-weight: 600;
  }
  .text {
    display: grid;
    min-width: 0;
    gap: 2px;
    padding-right: 44px;
  }
  .text > * {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  small {
    font-size: 12px;
    color: var(--text-subtle);
  }
  .edit {
    grid-area: 1/3;
    justify-self: end;
  }
  @media (hover: hover) {
    .row:not(:hover, :focus-within) .edit {
      opacity: 0;
    }
  }
  @media (max-width: 600px) {
    .row {
      grid-template-columns: 28px minmax(0, 1fr) 44px 44px;
      gap: 4px;
      padding: 0;
    }
    .go {
      grid-column: 1/3;
      row-gap: 2px;
      padding: 8px 0;
    }
    .icon {
      grid-row: 1/3;
    }
    .text {
      grid-column: 2;
      padding: 0;
    }
  }
</style>
