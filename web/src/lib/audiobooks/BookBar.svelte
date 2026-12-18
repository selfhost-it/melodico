<script lang="ts">
  import { m } from '../paraglide/messages';
  import { percent } from './format';
  import type { AudiobookDetail } from './types';
  let { detail, position }: { detail: AudiobookDetail; position: number } = $props();
  const progress = $derived(percent(detail.book, position));
</script>

<div class="bar" role="progressbar" aria-label={m.book_whole()} aria-valuenow={progress}>
  <span style:width="{progress}%"></span>
  {#each detail.chapters.slice(1) as ch (ch.idx)}
    <i style:left="{(100 * ch.start_ms) / (detail.book.duration_ms || 1)}%"></i>
  {/each}
</div>

<style>
  .bar {
    height: var(--bar-height, 6px);
    position: relative;
    overflow: hidden;
    border-radius: 20px;
    background: var(--white-14);
  }
  span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  i {
    position: absolute;
    inset-block: 0;
    width: 2px;
    background: var(--bg);
  }
</style>
