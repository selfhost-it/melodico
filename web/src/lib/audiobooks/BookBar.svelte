<script lang="ts">
  import { m } from '../paraglide/messages';
  import { percent } from './format';
  import type { AudiobookDetail } from './types';
  let {
    detail,
    position,
    finished
  }: { detail: AudiobookDetail; position: number; finished: boolean } = $props();
  const progress = $derived(percent(detail.book, position));
</script>

<div
  class="bar"
  class:finished
  role="progressbar"
  aria-label={m.book_progress_label()}
  aria-valuenow={progress}
>
  <span style:width="{progress}%"></span>
  {#each detail.chapters.slice(1) as ch (ch.idx)}
    <i style:left="{(100 * ch.start_ms) / (detail.book.duration_ms || 1)}%"></i>
  {/each}
</div>

<style>
  .bar {
    height: 8px;
    position: relative;
    overflow: hidden;
    border-radius: 4px;
    background: var(--white-16);
  }
  span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .finished span {
    background: #8a8a93;
  }
  i {
    position: absolute;
    inset-block: 0;
    width: 2px;
    background: rgba(11, 11, 15, 0.55);
  }
</style>
