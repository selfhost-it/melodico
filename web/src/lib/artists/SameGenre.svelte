<script lang="ts">
  import { resolve } from '$app/paths';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import ArtistImage from './ArtistImage.svelte';
  import type { Artist } from './list';

  /**
   * "Nella tua libreria, stesso genere": the most played of the `count` other main
   * artists of the genre of the artist; each opens its page.
   */
  let { artists, count, genre }: { artists: Artist[]; count: number; genre?: string | null } =
    $props();
</script>

<section aria-labelledby="same-genre-title">
  <div class="head">
    <h2 id="same-genre-title">{m.artist_similar()}</h2>
    <p>
      {artists.length && genre ? m.artist_similar_note({ count, genre }) : m.artist_similar_none()}
    </p>
  </div>
  {#if artists.length}
    <ul>
      {#each artists as artist (artist.id)}
        <li>
          <a href={resolve('/(app)/artists/[id]', { id: String(artist.id) })}>
            <span class="photo">
              <ArtistImage id={artist.id} name={artist.name} image={artist.image} size={256} />
            </span>
            <span class="name">{artistName(artist.name)}</span>
            <span class="meta">{m.tracks_count({ count: artist.track_count })}</span>
          </a>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-4);
    align-items: baseline;
    margin-bottom: var(--space-4);
  }

  .head h2 {
    margin: 0;
  }

  p {
    margin: 0;
    color: var(--text-muted);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: var(--space-6);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  a {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    align-items: center;
    text-align: center;
  }

  a:hover {
    text-decoration: none;
  }

  .photo {
    position: relative;
    width: 100%;
    aspect-ratio: 1;
    border-radius: 50%;
    overflow: hidden;
    box-shadow: var(--shadow-card);
  }

  .name {
    max-width: 100%;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  a:hover .name {
    text-decoration: underline;
  }

  .meta {
    margin-top: -6px;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
</style>
