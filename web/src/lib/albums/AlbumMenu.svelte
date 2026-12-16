<script lang="ts">
  import type { Snippet } from 'svelte';
  import { menu } from '../actions/actions';
  import type { components } from '../api/schema';
  import ContextMenu from '../components/ContextMenu.svelte';
  import type { Features, Me } from '../shell/session';

  type Album = components['schemas']['AlbumCard'];

  /**
   * The right-click menu of every album in `children`: it acts on the album of the element clicked,
   * the closest `[data-album]`, else the item of the virtual grid or the row of the table
   * (`[data-index]` into `albums`). One menu for the whole list instead of one per album keeps the
   * scroll through 8,000 albums light. Outside an album the browser shows its own menu. On touch,
   * a long press opens it. `features`, of the server info, adds "Cerca metadati".
   */
  let {
    albums,
    me,
    features,
    children
  }: { albums: readonly Album[]; me?: Me; features?: Features | null; children: Snippet } =
    $props();

  const byId = $derived(new Map(albums.map((a) => [a.id, a])));
  let album: Album | undefined = $state();
  const actions = $derived(
    album
      ? menu(
          {
            kind: 'album',
            id: album.id,
            title: album.title,
            artist_id: album.artist_id,
            cover_hash: album.cover_hash
          },
          me,
          features
        )
      : { items: [] }
  );

  function find(event: Event) {
    const element = (event.target as Element).closest<HTMLElement>('[data-album], [data-index]');
    const { album: id, index } = element?.dataset ?? {};
    return id ? byId.get(Number(id)) : index ? albums[Number(index)] : undefined;
  }

  function pick(event: MouseEvent) {
    album = find(event);
    if (!album) event.stopPropagation();
  }

  // A long press on touch opens the menu without a contextmenu event (Bits UI): pick the album at
  // the start of the touch instead; outside an album the menu has no entries and stays closed.
  function touch(event: PointerEvent) {
    if (event.pointerType !== 'mouse') album = find(event);
  }
</script>

<div class="albums" oncontextmenucapture={pick} onpointerdowncapture={touch}>
  <ContextMenu {...actions}>{@render children()}</ContextMenu>
</div>

<style>
  .albums,
  .albums > :global(.context-area) {
    height: 100%;
  }
</style>
