<script lang="ts">
  import Cover from '../components/Cover.svelte';
  import { albumCover, mixText, type Mix } from './home';

  let { mix }: { mix: Mix } = $props();
  const title = $derived(mixText(mix).title);
</script>

<div class="mosaic" aria-hidden="true">
  {#each [0, 1, 2, 3] as i (i)}
    {@const cover = mix.covers[i]}
    <Cover
      src={cover ? albumCover(cover.album_id, cover.cover_hash, 256) : undefined}
      seed={`${title} ${cover?.album_id ?? i}`}
    />
  {/each}
</div>

<style>
  .mosaic {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .mosaic :global(.cover) {
    border-radius: 0;
    box-shadow: none;
  }
</style>
