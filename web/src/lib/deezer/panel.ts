/**
 * The one panel "Metadati da Deezer" of the app, without a button of its own
 * (routes/(app)/+layout.svelte): "Cerca metadati" in the menu of an album opens it for that album.
 */
let opener: ((albumId: number, edition?: number) => void) | undefined;

/** Opens the panel for the album `albumId`; nothing before the panel is on the page. */
export function searchMetadata(albumId: number, edition?: number): void {
  opener?.(albumId, edition);
}

/** Makes `open` the opener of the panel; the function returned removes it. */
export function onSearchMetadata(open: (albumId: number, edition?: number) => void): () => void {
  opener = open;
  return () => {
    if (opener === open) opener = undefined;
  };
}
