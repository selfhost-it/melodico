type Open = (bookId: number, plot?: HTMLElement) => void;

let opener: Open | undefined;

export function openBookMetadata(bookId: number, plot?: HTMLElement) {
  opener?.(bookId, plot);
}

export function onOpenBookMetadata(open: Open) {
  opener = open;
  return () => {
    if (opener === open) opener = undefined;
  };
}

type OpenAuthor = (id: number, tagName: string, fallback?: HTMLElement) => void;

let authorOpener: OpenAuthor | undefined;

export const openAuthorMetadata: OpenAuthor = (...args) => authorOpener?.(...args);

export function onOpenAuthorMetadata(open: OpenAuthor) {
  authorOpener = open;
  return () => {
    if (authorOpener === open) authorOpener = undefined;
  };
}
