import type { components } from '../../api/schema';
import { valueOf } from '../../deezer/deezer';
import { m } from '../../paraglide/messages';

export type Comparison = components['schemas']['AlbumComparison'];
type Difference = components['schemas']['AlbumDifference'];
export type Choice = components['schemas']['AlbumChoice'];
export type Selection = Record<string, Choice>;

export function keepUnchanged(
  previous: Comparison,
  next: Comparison,
  selected: Selection
): Selection {
  if (previous.destination !== next.destination || previous.issue !== next.issue) return {};
  const old = new Map(previous.differences.map((row) => [row.pointer, row]));
  const kept: Selection = {};
  for (const row of next.differences) {
    const before = old.get(row.pointer);
    if (
      before &&
      selected[row.pointer] &&
      JSON.stringify(before.database) === JSON.stringify(row.database) &&
      JSON.stringify(before.file) === JSON.stringify(row.file)
    )
      kept[row.pointer] = selected[row.pointer];
  }
  return kept;
}

export function fieldName(pointer: string) {
  const [, part, index] = pointer.split('/');
  const key = pointer.split('/').at(-1) ?? '';
  const labels: Record<string, () => string> = {
    title: m.tag_title,
    name: m.author_edit_name,
    biography: m.author_bio,
    musicBrainzArtist: () => 'MusicBrainz ID',
    authors: m.openlibrary_field_authors,
    description: m.openlibrary_field_description,
    narrators: m.book_narrator,
    series: m.book_series,
    seriesIndex: m.resolve_book_number,
    publishers: m.resolve_publishers,
    languages: m.resolve_languages,
    isbn: () => 'ISBN',
    openLibraryWork: m.resolve_work,
    openLibraryEdition: () => m.openlibrary_edition() + ' · Open Library',
    year: m.tag_year,
    genres: m.deezer_field_genres,
    label: m.deezer_field_label,
    releaseDate: m.deezer_field_release_date,
    artists: m.nav_artists,
    guests: m.resolve_guests,
    disc: m.tag_disc,
    number: m.tag_track,
    totalTracks: m.deezer_field_track_count,
    totalDiscs: m.resolve_discs,
    compilation: m.deezer_type_compile,
    musicBrainzRecording: m.resolve_recording,
    musicBrainzRelease: m.resolve_release,
    musicBrainzReleaseGroup: m.resolve_group,
    musicBrainzTrack: () => m.tag_track() + ' MusicBrainz',
    musicBrainzArtists: () => m.nav_artists() + ' MusicBrainz',
    trackGain: () => m.resolve_gain() + ' · ' + m.tag_track(),
    trackPeak: () => m.resolve_peak() + ' · ' + m.tag_track(),
    albumGain: () => m.resolve_gain() + ' · ' + m.page_album(),
    albumPeak: () => m.resolve_peak() + ' · ' + m.page_album(),
    deezerId: () => 'Deezer ID',
    isrc: () => 'ISRC',
    upc: () => 'UPC'
  };
  const label = labels[key]?.() ?? key;
  if (part === 'artist') return m.page_artist() + ' · ' + label;
  return part === 'tracks' ? m.tag_track() + ' ' + (Number(index) + 1) + ' · ' + label : label;
}

export function fieldValue(row: Difference, choice: Choice) {
  const value = row[choice];
  if (typeof value === 'boolean') return value ? m.settings_yes() : m.settings_no();
  if (Array.isArray(value)) return value.join(', ') || m.deezer_value_empty();
  if (typeof value === 'string' && row.pointer.endsWith('/releaseDate'))
    return valueOf('release_date', value) ?? m.deezer_value_empty();
  return value == null || value === '' ? m.deezer_value_empty() : String(value);
}
