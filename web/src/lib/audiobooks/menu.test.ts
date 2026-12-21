import { onOpenBookMetadata } from '../openlibrary/panel';
import { expect, it } from 'vitest';
import { fakeBook } from './fake-book';
import { bookMenu } from './menu';
import type { Audiobook } from './types';

function menu(status: Audiobook['status'], series: string | null = null, download = false) {
  const book = { ...fakeBook().book, authors: ['Ada'], series, status };
  const state = { status, selected: false, playing: false, position: 2500, idx: 0 };
  const { items, header } = bookMenu(book, state, { download });
  return { labels: items.map((item) => ('separator' in item ? '—' : item.label)), header };
}

it('offers only the actions for the current listening status', () => {
  expect(menu('not_started').labels).toEqual(['Inizia', 'Segna come finito']);
  expect(menu('in_progress').labels).toEqual([
    'Riprendi',
    'Segna come finito',
    "Azzera l'avanzamento"
  ]);
  expect(menu('finished').labels).toEqual(['Riascolta', 'Segna come da iniziare']);
});

it('shows live listening progress or the status beside the author', () => {
  expect(menu('not_started').header.subtitle).toBe('Ada · Da iniziare');
  expect(menu('finished').header.subtitle).toBe('Ada · Finito');
  expect(menu('in_progress').header).toMatchObject({
    title: 'Book',
    subtitle: 'Ada · 13%'
  });
});

it('separates optional series and permitted downloads without empty groups', () => {
  expect(menu('finished', 'Tales', true).labels.slice(2)).toEqual([
    '—',
    'Vai alla serie',
    '—',
    'Scarica'
  ]);
  expect(menu('finished', null, true).labels.slice(2)).toEqual(['—', 'Scarica']);
  expect(menu('finished', 'Tales').labels.slice(2)).toEqual(['—', 'Vai alla serie']);
});

it('offers progress and folder actions on the page even for a book at the root', () => {
  function labels(status: Audiobook['status']) {
    const state = { status, selected: false, playing: false, position: 1000, idx: 0 };
    const { items } = bookMenu(fakeBook().book, state, { folder: '' });
    return items.map((item) => ('separator' in item ? '—' : item.label));
  }
  expect(labels('not_started')).toEqual(['Segna come finito', '—', 'Apri la cartella']);
  expect(labels('in_progress')).toEqual([
    'Segna come finito',
    "Azzera l'avanzamento",
    '—',
    'Apri la cartella'
  ]);
  expect(labels('finished')).toEqual(['Segna come da iniziare', '—', 'Apri la cartella']);
});

it('groups metadata with the folder on the page and after downloads in the catalogue', () => {
  const book = { ...fakeBook().book, series: 'Tales' };
  const state = {
    status: 'finished' as const,
    selected: false,
    playing: false,
    position: 0,
    idx: 0
  };
  function labels(context: Parameters<typeof bookMenu>[2]) {
    const { items } = bookMenu(book, state, { ...context, metadata: true });
    return items.map((item) => ('separator' in item ? '—' : item.label));
  }
  expect(labels({ folder: '' })).toEqual([
    'Segna come da iniziare',
    '—',
    'Cerca i metadati',
    'Apri la cartella'
  ]);
  expect(labels({ folder: null })).toEqual(['Segna come da iniziare', '—', 'Cerca i metadati']);
  expect(labels({ download: true }).slice(2)).toEqual([
    '—',
    'Vai alla serie',
    '—',
    'Scarica',
    'Cerca i metadati'
  ]);
  expect(labels({ download: false }).slice(2)).toEqual([
    '—',
    'Vai alla serie',
    '—',
    'Cerca i metadati'
  ]);
});

it('moves restart into the compact menu only while listening', () => {
  const { book } = fakeBook();
  const state = { status: book.status, selected: true, playing: true, position: 12000, idx: 1 };
  const context = { folder: '', restart: () => {} };
  expect(bookMenu(book, state, context).items[0]).toMatchObject({
    label: "Dall'inizio",
    onSelect: context.restart
  });
  expect(bookMenu(book, { ...state, status: 'finished' }, context).items[0]).toMatchObject({
    label: 'Segna come da iniziare'
  });
});

it('opens the shared panel for a finished book only when metadata is available', () => {
  const { book } = fakeBook();
  const state = {
    status: 'finished' as const,
    selected: false,
    playing: false,
    position: 12000,
    idx: 1
  };
  const opened: number[] = [];
  const dispose = onOpenBookMetadata((id) => opened.push(id));
  try {
    for (const context of [{ folder: null }, { download: true }]) {
      const action = (metadata: boolean) =>
        bookMenu(book, state, { ...context, metadata }).items.find(
          (item) => 'label' in item && item.label === 'Cerca i metadati'
        );
      expect(action(false)).toBeUndefined();
      const item = action(true);
      if (item && 'onSelect' in item) item.onSelect();
    }
    expect(opened).toEqual([book.id, book.id]);
  } finally {
    dispose();
  }
});

it('links to each credited author in catalogue and detail menus', () => {
  const { book } = fakeBook();
  const state = { status: book.status, selected: false, playing: false, position: 0, idx: 0 };
  for (const context of [{ folder: null }, { download: false }]) {
    const labels = (authors: string[], author_ids: number[]) =>
      bookMenu({ ...book, authors, author_ids }, state, context).items.flatMap((item) =>
        'label' in item && item.icon === 'user' ? [item.label] : []
      );
    expect(labels([], [])).toEqual([]);
    expect(labels(['Ada North'], [1])).toEqual(['Vai all’autore']);
    expect(labels(['Ada North', 'Bea West'], [1, 2])).toEqual([
      'Vai a Ada North',
      'Vai a Bea West'
    ]);
  }
});
