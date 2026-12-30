import { canEditCatalog, type CatalogAccess } from '../users/rights';
import type { components } from '../api/schema';
import { getLocale } from '../paraglide/runtime';
import { m } from '../paraglide/messages';

type Schema = components['schemas'];
export type Work = Schema['BookWorkSummary'];
export type Edition = Schema['BookEdition'];
export type Search = Schema['OpenLibrarySearch'];
export type Preview = Schema['OpenLibraryPreview'];
export type ImportRequest = Schema['OpenLibraryImportRequest'];
export type Mode = Schema['BookMode'];

export function searchable(
  me: CatalogAccess | undefined,
  features: { openlibrary: boolean; audiobooks: boolean } | null | undefined
): boolean {
  return !!features?.openlibrary && features.audiobooks && canEditCatalog(me, 'audiobooks');
}

// MARC includes bibliographic variants that are not language tags on every platform.
const aliases: Record<string, string> = {
  ita: 'it',
  eng: 'en',
  fre: 'fr',
  ger: 'de',
  dut: 'nl',
  chi: 'zh',
  gre: 'el',
  cze: 'cs',
  rum: 'ro',
  wel: 'cy'
};
const names = new Map<string, Intl.DisplayNames>();
export function languageName(code: string, locale: string): string {
  const lower = code.toLowerCase();
  if (!/^[a-z]{2,3}$/.test(lower)) return code.toUpperCase();
  let display = names.get(locale);
  if (!display) {
    display = new Intl.DisplayNames(locale, { type: 'language', fallback: 'none' });
    names.set(locale, display);
  }
  const name = display.of(aliases[lower] ?? lower);
  if (!name) return code.toUpperCase();
  return locale.startsWith('it') ? name.charAt(0).toLowerCase() + name.slice(1) : name;
}

export function metaOf(work: Work): string {
  const { languages, edition_count } = work;
  const first = languages
    .slice(0, 2)
    .map((code) => languageName(code, getLocale()))
    .join(', ');
  return [
    work.first_publish_year,
    edition_count == null ? undefined : m.openlibrary_editions({ count: edition_count }),
    languages.length > 2 ? first + ' +' + (languages.length - 2) : first
  ]
    .filter(Boolean)
    .join(' · ');
}

export function editionLabel(edition: Edition): string {
  const isbn = edition.isbn_13[0] ?? edition.isbn_10[0];
  return [
    edition.title,
    edition.languages.map((code) => languageName(code, getLocale())).join(', '),
    edition.publishers.join(', '),
    edition.publish_date,
    isbn && 'ISBN ' + isbn
  ]
    .filter(Boolean)
    .join(' · ');
}

export function coverUrl(id: number, size: number): string {
  return `/api/openlibrary/covers/${id}?size=${size}`;
}
