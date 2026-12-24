<script lang="ts">
  import { initials } from '../artists/initials';
  import { palette } from '../components/cover';
  import { authorImage } from './api';
  import type { Author } from './authors';

  let {
    author,
    size = 256,
    featured = false
  }: {
    author: Pick<Author, 'id' | 'name' | 'image'> & { first: { title: string } };
    size?: 64 | 128 | 256 | 512;
    featured?: boolean;
  } = $props();

  const colors = $derived(palette(author.first.title));
  const src = $derived(author.image && authorImage(author.id, size, author.image));
  let failed = $state<string>();
</script>

<span
  class="picture"
  class:featured
  aria-hidden="true"
  style:--bg-color={colors[0]}
  style:--highlight={colors[1]}
>
  {#if src && failed !== src}
    <img {src} alt="" loading="lazy" decoding="async" onerror={() => (failed = src)} />
  {:else}
    <span class="initials" data-initials={initials(author.name)}></span>
  {/if}
</span>

<style>
  .picture {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: inherit;
    container-type: inline-size;
    background:
      radial-gradient(
        120% 90% at 70% 0%,
        color-mix(in srgb, var(--highlight) 55%, transparent),
        transparent 60%
      ),
      linear-gradient(160deg, color-mix(in srgb, var(--bg-color) 70%, #24242d), #15151b 80%);
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .initials {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font: 700 36cqw/1 var(--font-display);
    letter-spacing: -0.04em;
    color: rgba(255, 255, 255, 0.22);
  }

  .featured .initials {
    bottom: 34%;
    font-size: 17cqw;
  }

  .initials::before {
    content: attr(data-initials);
  }
</style>
