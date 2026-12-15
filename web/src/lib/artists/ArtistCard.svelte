<script lang="ts">
  import { resolve } from '$app/paths';
  import { menu, play } from '../actions/actions';
  import ContextMenu from '../components/ContextMenu.svelte';
  import Icon from '../components/Icon.svelte';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import type { Me } from '../shell/session';
  import ArtistImage from './ArtistImage.svelte';
  import ArtistPicture from './ArtistPicture.svelte';
  import type { Artist } from './list';

  /**
   * The card of an artist in a grid: picture or initials, the letter of the index on
   * the first artist of each letter, a play button on hover and focus, an optional eyebrow ("1º ·
   * Elettronica" in "I più ascoltati"), the name and a subtitle. The whole card opens the artist
   * through the name link, one tab stop; the buttons sit above it. The
   * shared menu opens with a right click. `tabindex` lets a virtualized grid rove the focus. With
   * `find`, an artist without a picture shows "Cerca immagine".
   */
  let {
    artist,
    subtitle,
    me,
    letter,
    eyebrow,
    tabindex,
    find = false
  }: {
    artist: Artist;
    subtitle: string;
    me?: Me;
    letter?: string;
    eyebrow?: string;
    tabindex?: number;
    find?: boolean;
  } = $props();

  const name = $derived(artistName(artist.name));
  const target = $derived({ kind: 'artist', id: artist.id, name } as const);
</script>

<ContextMenu {...menu(target, me)}>
  <article class="card">
    <div class="art">
      <ArtistImage id={artist.id} {name} image={artist.image} />
      {#if letter}<span class="letter" aria-hidden="true">{letter}</span>{/if}
      {#if find && !artist.image}<ArtistPicture id={artist.id} {name} {tabindex} />{/if}
      <button
        type="button"
        class="play"
        aria-label={m.action_play({ title: name })}
        onclick={() => void play(target)}
        {tabindex}
      >
        <Icon name="play" />
      </button>
    </div>
    {#if eyebrow}<p class="eyebrow">{eyebrow}</p>{/if}
    <a href={resolve('/(app)/artists/[id]', { id: String(artist.id) })} class="name" {tabindex}>
      {name}
    </a>
    <p class="subtitle">{subtitle}</p>
  </article>
</ContextMenu>

<style>
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .art {
    position: relative;
    aspect-ratio: 4 / 5;
    border-radius: 18px;
    overflow: hidden;
    background: var(--surface-raised);
    box-shadow: var(--shadow-card);
  }

  .art > :global(.picture) {
    transition: transform 0.4s var(--ease-out);
  }

  .card:hover .art > :global(.picture) {
    transform: scale(1.04);
  }

  .letter {
    position: absolute;
    top: 10px;
    left: 10px;
    display: grid;
    place-items: center;
    min-width: 28px;
    height: 28px;
    padding: 0 8px;
    box-sizing: border-box;
    border-radius: var(--radius-full);
    background: rgba(11, 11, 15, 0.7);
    font-family: var(--font-display);
    font-size: 14px;
    font-weight: 700;
  }

  .play {
    position: absolute;
    z-index: 2;
    right: 10px;
    bottom: 10px;
    display: grid;
    place-items: center;
    width: 46px;
    height: 46px;
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: var(--shadow-button);
    cursor: pointer;
    opacity: 0;
    transform: translateY(6px);
    transition:
      opacity 0.2s ease,
      transform var(--duration-medium) var(--ease-out);
  }

  .card:hover .play,
  .card:focus-within .play {
    opacity: 1;
    transform: none;
  }

  /* On touch there is no hover to show it, and it sits above the link of the card. */
  @media (hover: none) {
    .play {
      opacity: 1;
      transform: none;
    }
  }

  .eyebrow {
    margin: 0 0 -6px;
    color: var(--text-2);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  .name {
    overflow: hidden;
    font-size: var(--font-size-lg);
    font-weight: 600;
    text-overflow: ellipsis;
    text-underline-offset: 3px;
    white-space: nowrap;
    /* A long press opens the menu of the artist, not the link preview of iOS. */
    -webkit-touch-callout: none;
  }

  /* The whole card opens the artist. */
  .name::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: 18px;
  }

  .subtitle {
    margin: -6px 0 0;
    overflow: hidden;
    color: var(--text-muted);
    font-size: var(--font-size-md);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
