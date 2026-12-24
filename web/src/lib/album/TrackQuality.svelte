<script lang="ts">
  import type { components } from '../api/schema';
  import { qualityOf } from './tracks';

  let { track }: { track: components['schemas']['Track'] } = $props();
  const quality = $derived(qualityOf(track.quality, track.file_size));
</script>

<span class="quality" title={quality.title}>
  <span class="format">
    <span class="codec" class:hires={track.quality.hires}>{quality.codec}</span>
    {#if quality.depth}<span class="depth num">{quality.depth}</span>{/if}
  </span>
  <span class="detail num">{quality.detail}</span>
</span>

<style>
  .quality {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .format {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .codec {
    padding: 1px 5px;
    border: 1px solid var(--white-24);
    border-radius: 5px;
    font-size: 0.625rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    color: var(--text-3);
  }

  .codec.hires {
    border-color: var(--accent);
    color: var(--accent);
  }

  .depth {
    font-size: var(--font-size-sm);
    font-weight: 600;
    color: var(--text-2);
  }

  .detail {
    font-size: var(--font-size-xs);
    color: var(--text-subtle);
    white-space: nowrap;
  }
</style>
