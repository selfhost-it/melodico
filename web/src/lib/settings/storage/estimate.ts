import type { components } from '../../api/schema';
import { formatNumber } from '../../i18n/format';
import { m } from '../../paraglide/messages';
import { categoryLabels } from './destinations';
import { nameOf } from './status';

export type Estimate = components['schemas']['TransferEstimate'];
type Counts = Estimate['counts'];

export function existing(counts: Counts) {
  return counts.available + counts.denied + counts.matching + counts.conflicts + counts.pending;
}

export function estimateLabel(category: Estimate['category']) {
  const library = category.startsWith('audiobook_') ? 'audiobooks' : 'music';
  const fields = {
    music_metadata: 'metadata',
    music_covers: 'covers',
    music_lyrics: 'lyrics',
    artist_metadata: 'artist_metadata',
    artist_photos: 'artist_photos',
    audiobook_metadata: 'metadata',
    audiobook_covers: 'covers'
  } as const;
  return nameOf(library) + ' · ' + categoryLabels[fields[category]]();
}

export function countLabel({ category, counts }: Estimate) {
  const count = existing(counts);
  switch (category) {
    case 'music_lyrics':
      return m.tracks_count({ count });
    case 'music_metadata':
      return m.albums_count({ count });
    case 'audiobook_metadata':
      return m.books_count({ count });
    default:
      return m.deezer_files({ count });
  }
}

export function explain(counts: Counts) {
  const messages = {
    matching: m.export_matching,
    denied: m.export_denied,
    conflicts: m.export_conflicts,
    pending: m.export_pending,
    missing: m.export_missing,
    instrumental: m.export_instrumental
  };
  return (Object.keys(messages) as (keyof typeof messages)[])
    .filter((key) => counts[key] > 0)
    .map((key) => messages[key]({ count: formatNumber(counts[key]) }))
    .join(' · ');
}
