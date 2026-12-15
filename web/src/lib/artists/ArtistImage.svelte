<script lang="ts">
  import { initials } from './initials';
  import { artistImage } from './list';

  /**
   * The picture of an artist, filling its container, which gives the shape; without a picture, or
   * when it fails to load, the initials of the name ("Nessuna immagine"). Decorative: the name is
   * next to it.
   */
  let {
    id,
    name,
    image,
    size = 256
  }: { id: number; name: string; image?: string | null; size?: 64 | 128 | 256 | 512 } = $props();

  let failed: number | undefined = $state();
</script>

<span class="picture" aria-hidden="true">
  {#if image && failed !== id}
    <img
      src={artistImage(id, size, image)}
      alt=""
      loading="lazy"
      decoding="async"
      onerror={() => (failed = id)}
    />
  {:else}
    <!-- Decorative, in the dim color of the design: drawn by CSS, outside the text that contrast rules check. -->
    <span class="initials" data-initials={initials(name)}></span>
  {/if}
</span>

<style>
  .picture {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: inherit;
    background: linear-gradient(160deg, #24242d, #15151b);
    container-type: inline-size;
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .initials::before {
    content: attr(data-initials);
    color: #3c3c48;
    font-family: var(--font-display);
    font-size: 36cqw;
    font-weight: 700;
    letter-spacing: -0.04em;
  }
</style>
