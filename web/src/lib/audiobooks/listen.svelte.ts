import { appBook } from './player.svelte';
import type { Audiobook } from './types';

export const search = $state({ value: '' });
export function stateOf(book: Audiobook) {
  const player = appBook();
  const selected = player.detail?.book.id === book.id;
  const position = selected ? player.position : (book.progress?.position_ms ?? 0);
  const idx = selected ? (player.chapter?.idx ?? 0) : (book.progress?.chapter_idx ?? 0);
  const status: Audiobook['status'] = selected
    ? position >= book.duration_ms
      ? 'finished'
      : 'in_progress'
    : book.status;
  return { selected, playing: selected && player.playing, position, idx, status };
}

export function listen(id: number, at?: number) {
  const player = appBook();
  if (player.detail?.book.id === id) {
    if (at !== undefined) return player.play(player.detail, at);
    if (player.playing) return player.pause();
  }
  return player.load(id, at);
}
