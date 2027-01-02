import type { components } from '../../api/schema';
import { formatClock, formatNumber } from '../../i18n/format';
import { m } from '../../paraglide/messages';

export type Review = components['schemas']['RecordingReview'];
export type Row = Review['rows'][number];
export type Choices = Record<number, boolean | undefined>;
export const endpoint = '/api/admin/library/albums/{id}/recordings';

export function groups(rows: Row[]) {
  return (['position', 'guests', null] as const)
    .map((kind) => ({
      kind,
      rows: rows.filter((row) => (row.can_confirm ? row.group : null) === kind)
    }))
    .filter((group) => group.rows.length > 0);
}

export function decisions(rows: Row[], choices: Choices) {
  return rows.flatMap(({ track_id, can_confirm }) => {
    const same = choices[track_id];
    return same === undefined || (same && !can_confirm) ? [] : [{ track_id, same }];
  });
}

export function comparisons(row: Row) {
  const fields = {
    title: m.tag_title,
    artist: m.tag_artist,
    album: m.tag_album,
    disc: m.tag_disc,
    number: m.tag_track,
    duration_ms: m.column_duration,
    recording_id: m.resolve_recording,
    release_id: m.resolve_release
  };
  return (Object.keys(fields) as (keyof typeof fields)[]).flatMap((key) => {
    const a = row.saved[key],
      b = row.current[key];
    const reason = key === 'duration_ms' ? 'duration' : key;
    if (a == null && b == null && !row.reasons.includes(reason)) return [];
    function render(value: string | number | null | undefined) {
      if (value == null) return m.recordings_missing();
      if (typeof value === 'string') return value;
      if (key !== 'duration_ms') return formatNumber(value);
      return a === b ? formatClock(value / 1000) : formatNumber(value) + ' ms';
    }
    return [
      {
        key,
        label: fields[key](),
        saved: render(a),
        current: render(b),
        differs: a !== b || row.reasons.includes(reason)
      }
    ];
  });
}
