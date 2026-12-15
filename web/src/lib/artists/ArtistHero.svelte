<script lang="ts">
  import { menu, play, playRadio, shuffle } from '../actions/actions';
  import type { components } from '../api/schema';
  import Button from '../components/Button.svelte';
  import { placeholder } from '../components/cover';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import { formatDuration } from '../i18n/format';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import type { Me } from '../shell/session';
  import ArtistImage from './ArtistImage.svelte';

  type ArtistPage = components['schemas']['ArtistPage'];

  /**
   * The head of the page of an artist: picture, "Artista · genre", the name, the counts,
   * and Riproduci, Casuale, "Radio dell’artista" (for a main artist) and the shared menu.
   */
  let { page, me }: { page: ArtistPage; me?: Me } = $props();

  const artist = $derived(page.artist);
  const name = $derived(artistName(artist.name));
  const target = $derived({ kind: 'artist', id: artist.id, name } as const);
  const meta = $derived(
    artist.album_count
      ? [
          m.albums_count({ count: artist.album_count }),
          m.tracks_count({ count: artist.track_count }),
          formatDuration(page.duration_ms / 1000)
        ].join(' · ')
      : // A guest may have tracks of its own on albums of others ("Artisti vari"), as Collaborations.
        [
          artist.track_count && m.tracks_count({ count: artist.track_count }),
          page.featured_count && m.artist_guest_meta({ count: page.featured_count })
        ]
          .filter(Boolean)
          .join(' · ')
  );
</script>

<section class="hero" aria-label={m.page_artist()} style:--glow={placeholder(artist.name)}>
  <div class="photo">
    <ArtistImage id={artist.id} name={artist.name} image={artist.image} size={512} />
  </div>
  <div class="text">
    <p class="eyebrow">
      {artist.genre ? m.artist_eyebrow({ genre: artist.genre }) : m.page_artist()}
    </p>
    <h1 class="page-title" tabindex="-1">{name}</h1>
    <p class="meta">{meta}</p>
    <div class="buttons">
      <Button variant="primary" size="lg" icon="play" onclick={() => void play(target)}>
        {m.artist_play()}
      </Button>
      <Button size="lg" icon="shuffle" onclick={() => void shuffle(target)}>
        {m.artist_shuffle()}
      </Button>
      {#if page.radio}
        <Button size="lg" icon="radio" onclick={() => void playRadio(artist.id)}>
          {m.artist_radio()}
        </Button>
      {/if}
      <DropdownMenu label={m.action_more({ title: name })} {...menu(target, me)} />
    </div>
  </div>
</section>

<style>
  .hero {
    position: relative;
    display: flex;
    gap: var(--space-8);
    align-items: flex-end;
    margin-bottom: var(--space-8);
    padding: var(--space-8);
    border-radius: var(--radius-2xl);
    overflow: hidden;
    isolation: isolate;
  }

  /* The colors of the artist, faint behind the head. */
  .hero::before {
    content: '';
    position: absolute;
    z-index: -1;
    inset: 0;
    background: var(--glow);
    opacity: 0.25;
    filter: blur(60px);
  }

  .photo {
    position: relative;
    flex: none;
    width: 220px;
    height: 220px;
    border-radius: 50%;
    overflow: hidden;
    box-shadow: var(--shadow-card);
  }

  .text {
    min-width: 0;
  }

  .eyebrow {
    margin: 0;
    color: var(--text-2);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  h1 {
    margin: var(--space-2) 0;
    font-family: var(--font-display);
    font-size: var(--font-size-hero);
    line-height: 1;
    letter-spacing: -0.03em;
    overflow-wrap: anywhere;
  }

  .meta {
    margin: 0 0 var(--space-5);
    color: var(--text-2);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: center;
  }

  @media (max-width: 800px) {
    .hero {
      flex-direction: column;
      align-items: flex-start;
      padding: var(--space-5);
    }

    .photo {
      width: 160px;
      height: 160px;
    }

    h1 {
      font-size: var(--font-size-h1);
    }
  }
</style>
