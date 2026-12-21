<script lang="ts">
  import { resolve } from '$app/paths';
  import { menu, play } from '../actions/actions';
  import ContextMenu from '../components/ContextMenu.svelte';
  import PortraitCard from '../components/PortraitCard.svelte';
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
   * `find`, an artist without a picture shows "Cerca artista".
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
  <PortraitCard
    href={resolve('/(app)/artists/[id]', { id: String(artist.id) })}
    {name}
    {subtitle}
    {letter}
    {eyebrow}
    {tabindex}
    playLabel={m.action_play({ title: name })}
    onplay={() => void play(target)}
  >
    {#snippet picture()}
      <ArtistImage id={artist.id} {name} image={artist.image} />
    {/snippet}
    {#snippet action()}
      {#if find && !artist.image}<ArtistPicture id={artist.id} {name} {tabindex} />{/if}
    {/snippet}
  </PortraitCard>
</ContextMenu>
