import { expect, it } from 'vitest';
import { searchable, languageName, metaOf, editionLabel, coverUrl } from './openlibrary';

it('requires both features and an admin with Audiobooks access', () => {
  const me: Parameters<typeof searchable>[0] = { role: 'admin', libraries: ['audiobooks'] };
  const features = { openlibrary: true, audiobooks: true };
  expect(searchable(me, features)).toBe(true);
  expect(searchable(undefined, features)).toBe(false);
  expect(searchable({ ...me, role: 'user' }, features)).toBe(false);
  expect(searchable({ ...me, libraries: ['music'] }, features)).toBe(false);
  expect(searchable(me, undefined)).toBe(false);
  expect(searchable(me, { ...features, openlibrary: false })).toBe(false);
  expect(searchable(me, { ...features, audiobooks: false })).toBe(false);
});

it('localizes MARC language names and keeps unknown codes', () => {
  expect(['ita', 'eng', 'fre', 'ger', 'xyz', '???'].map((c) => languageName(c, 'it'))).toEqual([
    'italiano',
    'inglese',
    'francese',
    'tedesco',
    'XYZ',
    '???'
  ]);
  expect(languageName('ita', 'en')).toBe('Italian');
});

it('summarizes works even when dates or languages are missing', () => {
  const work = { id: 'OL1W', title: 'Book', authors: [], languages: [] };
  expect(metaOf(work)).toBe('');
  expect(metaOf({ ...work, edition_count: 1 })).toBe('1 edizione');
  expect(
    metaOf({
      ...work,
      first_publish_year: 1980,
      edition_count: 133,
      languages: ['ita', 'eng', 'fre', 'ger', 'spa']
    })
  ).toBe('1980 · 133 edizioni · italiano, inglese +3');
});

it('prefers the longer ISBN and omits unavailable edition details', () => {
  const edition = {
    id: 'OL2M',
    title: 'Titolo',
    languages: ['ita'],
    publishers: ['Editore'],
    publish_date: '1988',
    isbn_13: ['9780140328721'],
    isbn_10: ['0140328726'],
    external_ids: {},
    cover_ids: [],
    fetched_at: 1
  };
  expect(editionLabel(edition)).toBe('Titolo · italiano · Editore · 1988 · ISBN 9780140328721');
  expect(
    editionLabel({ ...edition, languages: [], publishers: [], publish_date: null, isbn_13: [] })
  ).toBe('Titolo · ISBN 0140328726');
  expect(coverUrl(43, 128)).toBe('/api/openlibrary/covers/43?size=128');
});
