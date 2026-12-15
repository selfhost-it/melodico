import type { components } from '../api/schema';
import { getLocale } from '../paraglide/runtime';
import { m } from '../paraglide/messages';

/** An album that a Deezer search found, with its match with the album of the library. */
export type Found = components['schemas']['DeezerAlbumMatch'];
/** Step 2: the data of the album against those of Deezer. */
export type Preview = components['schemas']['DeezerPreview'];
export type Row = components['schemas']['DeezerField'];
/** "Sostituisci con Deezer" or "Completa solo i campi vuoti". */
export type Mode = components['schemas']['DeezerMode'];

/**
 * Whether `me` may search Deezer for metadata: Deezer on (`features` of the server info), and the
 * permission "Modificare i metadati".
 */
export function searchable(
  me: { permissions: string[] } | undefined,
  features: { deezer: boolean } | null | undefined
): boolean {
  return !!features?.deezer && !!me?.permissions.includes('edit_metadata');
}

/** The color of "Corrispondenza": the accent from 85 %, yellow from 50 %, else grey. */
export function tone(score: number): 'high' | 'mid' | 'low' {
  return score >= 85 ? 'high' : score >= 50 ? 'mid' : 'low';
}

/** The kind of a Deezer album as the user reads it; an unknown kind as it is. */
export function recordType(type: string | null | undefined): string | undefined {
  switch (type) {
    case 'album':
      return m.deezer_type_album();
    case 'ep':
      return m.deezer_type_ep();
    case 'single':
      return m.deezer_type_single();
    case 'compile':
      return m.deezer_type_compile();
    default:
      return type ?? undefined;
  }
}

/** "2024 · Album · 8 brani · Label", what Deezer does not say left out. */
export function metaOf(found: Found): string {
  return [
    found.release_date?.slice(0, 4),
    recordType(found.record_type),
    m.deezer_tracks({ count: found.track_count }),
    found.label
  ]
    .filter((part) => !!part)
    .join(' · ');
}

/** The name of a row of the comparison table. */
export function fieldLabel(field: Row['field']): string {
  return {
    title: m.deezer_field_title,
    artist: m.deezer_field_artist,
    release_date: m.deezer_field_release_date,
    label: m.deezer_field_label,
    genres: m.deezer_field_genres,
    track_count: m.deezer_field_track_count
  }[field]();
}

/** What the import makes of a field: "Uguale", "Resta il tuo", "Sostituito", "Aggiunto". */
export function outcomeLabel(outcome: Row['outcome']): string {
  return {
    same: m.deezer_outcome_same,
    kept: m.deezer_outcome_kept,
    replaced: m.deezer_outcome_replaced,
    added: m.deezer_outcome_added
  }[outcome]();
}

/**
 * A value of the table as the user reads it: a release date in words ("15 marzo 2024", "marzo
 * 2024"), a year as it is; undefined when empty.
 */
export function valueOf(field: Row['field'], value: string | null | undefined): string | undefined {
  if (!value) return undefined;
  const date = field === 'release_date' && /^(\d{4})-(\d{2})(?:-(\d{2}))?$/.exec(value);
  if (!date) return value;
  const [, year, month, day] = date;
  const at = new Date(Date.UTC(Number(year), Number(month) - 1, Number(day ?? 1)));
  return new Intl.DateTimeFormat(getLocale(), {
    day: day ? 'numeric' : undefined,
    month: 'long',
    year: 'numeric',
    timeZone: 'UTC'
  }).format(at);
}

/** The URL of the cover of `found`, served by melodico from its Deezer archive; none without one. */
export function coverOf(found: Found): string | undefined {
  return found.has_cover ? `/api/deezer/albums/${found.id}/cover?size=128` : undefined;
}

/**
 * The result that `key` chooses in a list of `count` from `index`, as in a radio group: the arrows
 * move and wrap around, Home and End go to the ends; undefined for another key.
 */
export function move(index: number, key: string, count: number): number | undefined {
  if (count === 0) return undefined;
  switch (key) {
    case 'ArrowDown':
    case 'ArrowRight':
      return (index + 1) % count;
    case 'ArrowUp':
    case 'ArrowLeft':
      return (index - 1 + count) % count;
    case 'Home':
      return 0;
    case 'End':
      return count - 1;
    default:
      return undefined;
  }
}
