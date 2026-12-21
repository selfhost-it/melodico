import { resolve } from '$app/paths';
import type { Audiobook } from '../audiobooks/types';
import { listen } from '../audiobooks/listen.svelte';
import { appBook } from '../audiobooks/player.svelte';
import { m } from '../paraglide/messages';
import { nextAction, nextBook, type Author } from './authors';

export const authorHref = (id: number) => resolve('/(app)/authors/[id]', { id: String(id) });

/** Cards and table rows always describe and play the same volume. */
export function playback(author: Author) {
  const player = appBook();
  const id = player.detail?.book.id;
  const book = nextBook(author.books, id);
  const selected = id === book.id;
  return bookPlayback(book, selected, player.playing);
}

export function bookPlayback(book: Audiobook, selected: boolean, playing: boolean) {
  const action = nextAction(book, selected, playing);
  const label = {
    pause: m.author_play_pause,
    resume: m.author_play_resume,
    start: m.author_play_start,
    again: m.author_play_again
  }[action];

  return {
    selected,
    playing: action === 'pause',
    playLabel: label({ title: book.title }),
    onplay: () => void listen(book.id)
  };
}
