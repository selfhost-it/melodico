<script lang="ts">
  import BookmarkDialog from './BookmarkDialog.svelte';
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { deleteBookmark } from './api';
  import { clock } from './format';
  import { appBook } from './player.svelte';
  import type { AudiobookBookmark, AudiobookDetail } from './types';
  let {
    detail,
    marks,
    editable = false
  }: { editable?: boolean; detail: AudiobookDetail; marks: AudiobookBookmark[] } = $props();
</script>

<ul>
  {#each [...marks].sort((a, b) => a.position_ms - b.position_ms) as mark (mark.id)}
    {@const ch = detail.chapters[mark.chapter_idx]}
    <li>
      <button type="button" class="go" onclick={() => appBook().play(detail, mark.position_ms)}>
        <Icon name="bookmark" size={16} />
        <span>
          <strong>{mark.note || m.book_blank()}</strong>
          <small>
            {m.book_chapter({ n: mark.chapter_idx + 1 })} · {clock(
              mark.position_ms - (ch?.start_ms ?? 0)
            )} · {ch?.title ?? ''}
          </small>
        </span>
      </button>
      {#if editable}<BookmarkDialog id={detail.book.id} position={mark.position_ms} {mark} />{/if}
      <Button
        variant="icon"
        icon="trash"
        label={m.book_delete()}
        onclick={() => deleteBookmark(detail.book.id, mark.id)}
      />
    </li>
  {:else}
    <li>{editable ? m.book_none() : m.book_no_marks()}</li>
  {/each}
</ul>

<style>
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li,
  .go {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  li {
    color: var(--text-muted);
    padding: 8px 0;
  }
  .go {
    flex: 1;
    min-width: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    border: 0;
    text-align: left;
    cursor: pointer;
    min-height: 44px;
  }
  .go:hover strong {
    text-decoration: underline;
  }
  span {
    display: grid;
    gap: 4px;
    overflow-wrap: anywhere;
    min-width: 0;
    color: var(--text);
  }
  small {
    color: var(--text-muted);
  }
</style>
