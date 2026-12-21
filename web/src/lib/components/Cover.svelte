<script lang="ts">
  import { coverSizes, placeholder, type CoverSize } from './cover';

  /**
   * A cover, square by default: the image loads lazily over a gradient placeholder, which stays when there is no
   * image or it fails to load. Without `size` it fills the width of its container.
   */
  let {
    src,
    alt = '',
    seed,
    size,
    ratio
  }: { src?: string; alt?: string; seed: string; size?: CoverSize; ratio?: string } = $props();

  let failed: string | undefined = $state();
</script>

<div
  class="cover"
  style:aspect-ratio={ratio}
  style:--cover-size={size ? `${coverSizes[size]}px` : undefined}
  style:background={placeholder(seed)}
>
  {#if src && src !== failed}
    <!-- No decoding="async": a cover from the cache paints with the page, without a flash of the placeholder. -->
    <img {src} {alt} loading="lazy" onerror={() => (failed = src)} />
  {/if}
</div>

<style>
  .cover {
    position: relative;
    width: var(--cover-size, 100%);
    aspect-ratio: 1;
    border-radius: var(--radius-xl);
    overflow: hidden;
    box-shadow: var(--shadow-card);
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
