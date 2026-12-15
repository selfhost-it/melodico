<script lang="ts">
  import type { components } from '../api/schema';
  import Chip from '../components/Chip.svelte';
  import { m } from '../paraglide/messages';

  /** "Filtra per genere" of the Albums page: "Tutti", then each genre with its albums. */
  let {
    genres,
    total,
    selected,
    onpick
  }: {
    genres: readonly components['schemas']['Genre'][];
    /** The albums of the library: the count of "Tutti". */
    total?: number;
    selected?: number;
    onpick: (genre: number | undefined) => void;
  } = $props();
</script>

<div class="genres" role="group" aria-label={m.albums_genres()}>
  <Chip pressed={selected === undefined} count={total} onclick={() => onpick(undefined)}>
    {m.albums_genre_all()}
  </Chip>
  {#each genres.filter((g) => g.album_count > 0) as genre (genre.id)}
    <Chip
      pressed={selected === genre.id}
      count={genre.album_count}
      onclick={() => onpick(genre.id)}
    >
      {genre.name}
    </Chip>
  {/each}
</div>

<style>
  .genres {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
