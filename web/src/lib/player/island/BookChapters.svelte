<script lang="ts">
  import { clock, remaining } from '../../audiobooks/format';
  import { appBook } from '../../audiobooks/player.svelte';
  import type { AudiobookDetail } from '../../audiobooks/types';
  import Icon from '../../components/Icon.svelte';
  import { m } from '../../paraglide/messages';

  let {
    detail,
    idx,
    onexit
  }: {
    detail: AudiobookDetail;
    idx: number;
    onexit: () => void;
  } = $props();

  const source = appBook();
  const nearby = $derived(detail.chapters.slice(Math.max(0, idx - 1), idx + 3));
  const left = $derived(remaining(detail.book.duration_ms - source.position, source.speed));
</script>

<div class="chapters">
  <div class="summary">
    <h2>{m.book_player_chapters()}</h2>
    <span class="num">
      {m.book_player_progress({ n: idx + 1, total: detail.book.chapter_count, left })}
    </span>
  </div>
  {#each nearby as chapter (chapter.idx)}
    {@const length = chapter.end_ms - chapter.start_ms}
    {@const current = chapter.idx === idx}
    {@const past = chapter.idx < idx}
    <button
      type="button"
      class="chapter"
      class:current
      class:past
      aria-current={current ? 'true' : undefined}
      onclick={() => source.play(detail, chapter.start_ms)}
    >
      <span class="number num">
        {#if past}<Icon name="check" size={12} />{:else}{chapter.idx + 1}{/if}
      </span>
      <span class="name">
        {chapter.title}
        {#if current}
          <span class="track" aria-hidden="true">
            <span
              style:width="{(100 * (source.position - chapter.start_ms)) / Math.max(1, length)}%"
            ></span>
          </span>
        {/if}
      </span>
      <span class="duration num">{clock(length)}</span>
    </button>
  {/each}
  <button class="exit" type="button" onclick={onexit}>{m.book_player_exit()}</button>
</div>

<style>
  .chapters {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-top: 12px;
    border-top: 1px solid var(--white-08);
  }
  .summary {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 6px;
    margin-bottom: 6px;
  }
  h2 {
    margin: 0;
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .summary span,
  .duration {
    font-size: var(--font-size-sm);
    color: var(--text-muted);
  }
  button {
    border: 0;
    background: transparent;
    font: inherit;
    font-size: var(--font-size-md);
    cursor: pointer;
  }
  .chapter {
    display: grid;
    grid-template-columns: 24px minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    padding: 4px 8px;
    min-height: 52px;
    border-radius: var(--radius-lg);
    color: var(--text-2);
    font-weight: 500;
    text-align: left;
  }
  .chapter:hover,
  .current {
    background: var(--white-06);
  }
  .number {
    display: grid;
    place-items: center;
    box-sizing: border-box;
    height: 24px;
    border-radius: 50%;
    border: 1px solid var(--white-16);
    font-size: var(--font-size-xs);
    color: var(--text-3);
  }
  .name {
    white-space: nowrap;
    text-overflow: ellipsis;
    overflow: hidden;
  }
  .past,
  .past .number {
    color: var(--text-muted);
  }
  .current {
    color: var(--text);
    font-weight: 600;
  }
  .current .number {
    background: var(--accent);
    border: 0;
    color: var(--on-accent);
    font-weight: 700;
  }
  .track,
  .track span {
    display: block;
    height: 3px;
    border-radius: var(--radius-full);
  }
  .track {
    margin-top: 6px;
    background: var(--white-14);
    overflow: hidden;
  }
  .track span {
    background: var(--accent);
  }
  .duration {
    font-weight: 400;
  }
  .exit {
    margin-top: 8px;
    min-height: 36px;
    border-radius: var(--radius-full);
    color: var(--text-muted);
  }
  .exit:hover {
    color: var(--text);
    background: var(--surface-elevated);
  }
</style>
