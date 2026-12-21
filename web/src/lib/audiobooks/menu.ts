import { openBookMetadata } from '../openlibrary/panel';
import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { download } from '../actions/download';
import type { MenuHeader, MenuItem } from '../components/menu';
import { folderHref, namesOf } from '../folders/folders';
import { m } from '../paraglide/messages';
import { action, cover, percent } from './format';
import { listen, type stateOf } from './listen.svelte';
import { appBook } from './player.svelte';
import type { Audiobook } from './types';

/** Track focus until playback or progress finishes changing the list order. */
export type RestoreFocus = (id: number) => () => void;

export function bookMenu(
  book: Audiobook,
  state: ReturnType<typeof stateOf>,
  context: { metadata?: boolean } & (
    { download: boolean } | { folder: string | null; restart?: () => void }
  ),
  restore?: RestoreFocus
) {
  const { id, title } = book;
  async function run(action: () => Promise<void> | void) {
    const finish = restore?.(id);
    try {
      await action();
    } finally {
      finish?.();
    }
  }

  const status =
    state.status === 'in_progress'
      ? percent(book, state.position) + '%'
      : state.status === 'finished'
        ? m.book_finished()
        : m.book_new();
  const header: MenuHeader = {
    title,
    cover: cover(book, 64) ?? null,
    ratio: '5 / 7',
    subtitle: [book.authors[0], status].filter(Boolean).join(' · ')
  };
  const items: MenuItem[] = [];
  if ('download' in context)
    items.push({
      label: state.playing ? m.action_pause({ title }) : action(state.status),
      icon: state.playing ? 'pause' : 'play',
      onSelect: () => void run(() => listen(id))
    });
  if ('folder' in context && context.restart && state.status === 'in_progress') {
    items.push({ label: m.book_restart(), icon: 'refresh', onSelect: context.restart });
  }
  if (state.status !== 'finished') {
    items.push({
      label: m.book_finish(),
      icon: 'check',
      onSelect: () => void run(() => appBook().mark(id, book.duration_ms))
    });
  }
  if (state.status !== 'not_started') {
    items.push({
      label: state.status === 'finished' ? m.book_unfinish() : m.book_reset(),
      icon: 'refresh',
      onSelect: () => void run(() => appBook().mark(id, null))
    });
  }
  const links: MenuItem[] = [];
  if ('download' in context && book.series) {
    links.push({
      label: m.book_go_series(),
      icon: 'audiobook',
      onSelect: () => void goto(resolve('/(app)/audiobooks/[id]#serie', { id: String(id) }))
    });
  }
  for (const author of new Set(book.author_ids)) {
    const name = book.authors[book.author_ids.indexOf(author)];
    links.push({
      label: book.authors.length === 1 ? m.book_go_author() : m.book_go_named_author({ name }),
      icon: 'user',
      onSelect: () => void goto(resolve('/(app)/authors/[id]', { id: String(author) }))
    });
  }
  if (links.length) items.push({ separator: true }, ...links);
  const actions: MenuItem[] = [];
  if ('download' in context && context.download) {
    actions.push({
      label: m.action_download(),
      icon: 'download',
      onSelect: () => download('audiobook', id)
    });
  }
  if (context.metadata) {
    actions.push({
      label: m.book_metadata(),
      icon: 'search',
      onSelect: () => openBookMetadata(id)
    });
  }
  if ('folder' in context && context.folder !== null) {
    const { folder } = context;
    actions.push({
      label: m.book_folder(),
      icon: 'folder',
      // eslint-disable-next-line svelte/no-navigation-without-resolve -- folderHref resolves the section
      onSelect: () => void goto(folderHref('audiobooks', namesOf(folder)))
    });
  }
  if (actions.length) items.push({ separator: true }, ...actions);
  return { header, items, menuLabel: m.action_menu({ title }) };
}
