import { formatNumber } from '../../i18n/format';
import { m } from '../../paraglide/messages';
import { fieldName } from './decision';
import type { SyncIssue } from './issues';
import { folderOf, reasonOf } from './status';

export function schemaProblem(detail?: string | null) {
  switch (detail) {
    case 'document exceeds the size limit':
      return m.sync_schema_large();
    case 'document exceeds the nesting or value limit':
      return m.sync_schema_complex();
  }
  // Accept only a diagnostic about a JSON field. Never echo arbitrary file contents.
  const parts =
    /^expected ([a-zA-Z ]+) at ((?:\/[a-zA-Z0-9_?-]{1,64})*)(?:, found (string|number|boolean|array|object|null))?$/.exec(
      detail ?? ''
    );
  if (!parts) return m.sync_schema_invalid();
  const field =
    parts[2]
      .slice(1)
      .split('/')
      .map((part, i) => (/^\d+$/.test(part) ? '[' + part + ']' : (i ? '.' : '') + part))
      .join('') || 'melodico.json';
  const types = new Map([
    ['string', m.sync_type_text],
    ['number', m.sync_type_number],
    ['integer', m.sync_type_number],
    ['array', m.sync_type_list],
    ['object', m.sync_type_object],
    ['boolean', m.sync_type_boolean],
    ['null', m.sync_type_null],
    ['required property', m.sync_schema_required],
    ['a declared property', m.sync_schema_declared]
  ]);
  const expected = (types.get(parts[1]) ?? m.sync_schema_value)();
  const found = types.get(parts[3])?.();
  return found
    ? m.sync_schema_text({ field, expected, found })
    : m.sync_schema_expected({ field, expected });
}

export const sharedArtist = (item: SyncIssue) =>
  item.kind === 'shared_profile' || item.kind === 'shared_photo';

export function titleOf(item: SyncIssue) {
  if (sharedArtist(item) || item.kind === 'artist_profile') {
    const artist = item.creator || item.title || item.folder || m.page_artist();
    return sharedArtist(item) && item.detail ? artist + ' · ' + item.detail : artist;
  }
  const title = item.title || item.folder || folderOf(item.library);
  return item.detail && ['lyrics', 'covers'].includes(item.category)
    ? title + ' · ' + item.detail
    : title;
}
export const fullTitle = (item: SyncIssue) =>
  [titleOf(item), item.creator].filter(Boolean).join(' · ');
type Description = { heading: string; text: string; location?: string };

function rootProblem(item: SyncIssue) {
  const full = item.reason === 'out_of_space';
  const blocked = item.reason === 'permission_denied' || item.reason === 'read_only_mount';
  const advice = full
    ? m.sync_full_advice()
    : blocked
      ? m.sync_readonly_advice()
      : m.sync_root_advice();
  return {
    heading: full ? m.sync_full_title() : blocked ? m.sync_readonly_title() : m.sync_root_title(),
    text: [m.sync_waiting({ count: formatNumber(item.pending) }), advice].join(' ')
  };
}

export function describe(item: SyncIssue, local: boolean): Description {
  const { kind, detail, reason } = item;
  const waiting = m.sync_waiting_db();
  const both = m.sync_both();
  switch (kind) {
    case 'root':
      return rootProblem(item);
    case 'missing':
      return { heading: m.sync_removed_title(), text: m.sync_removed_text(), location: waiting };
    case 'invalid':
      return { heading: m.sync_schema_title(), text: schemaProblem(detail), location: waiting };
    case 'future':
      return {
        heading: m.sync_version_title(),
        text:
          detail && /^\d+$/.test(detail)
            ? m.sync_version_text({ file: detail, server: item.library === 'audiobooks' ? 1 : 2 })
            : m.sync_format_unknown(),
        location: waiting
      };
    case 'edition':
      return { heading: m.sync_edition_title(), text: m.sync_edition_text(), location: waiting };
    case 'conflict':
    case 'changed':
      if (local && detail && /^\/(album|artist|audiobook|tracks\/\d+)\/[a-zA-Z]+$/.test(detail))
        return {
          heading: m.sync_edit_title(),
          text: m.sync_edit_text({ fields: fieldName(detail) }),
          location: both
        };
      return { heading: m.sync_conflict_title(), text: m.sync_conflict_text(), location: both };
    case 'lyrics_ambiguous':
      return {
        heading: m.recordings_lyrics(),
        text: m.recordings_lyrics_hint(),
        location: waiting
      };
    case 'ambiguous':
      if (decision(item) === 'recordings' && item.tracks) {
        return {
          heading:
            item.tracks === 1
              ? m.recordings_one()
              : m.recordings_many({ count: formatNumber(item.tracks) }),
          text: m.recordings_hint(),
          location: waiting
        };
      }
      if (item.library === 'music') {
        if (detail === 'artist_identity')
          return {
            heading: m.recordings_profile(),
            text: m.sync_artist_profile_hint(),
            location: waiting
          };
        if (detail === 'export_changed')
          return {
            heading: m.recordings_export(),
            text: m.recordings_export_hint(),
            location: waiting
          };
        if (detail === 'unmatched_paths')
          return {
            heading: m.recordings_paths(),
            text: m.sync_ambiguous_hint(),
            location: waiting
          };
      }
      return {
        heading: m.sync_ambiguous(),
        text:
          item.library === 'audiobooks' ? m.sync_book_ambiguous_hint() : m.sync_ambiguous_hint(),
        location: waiting
      };
    case 'unreadable':
      return {
        heading: m.sync_unreadable(),
        text: reasonOf({ reason: reason ?? 'io' }),
        location: waiting
      };
    case 'shared_profile':
    case 'shared_photo':
      return {
        heading: kind === 'shared_profile' ? m.sync_shared_profile() : m.sync_shared_photo(),
        text: m.sync_shared_hint(),
        location: reason ? m.sync_pending() + ' · ' + reasonOf({ reason }) : undefined
      };
    case 'artist_photo':
      return {
        heading: m.sync_artist_photo(),
        text: m.sync_artist_photo_hint(),
        location: both
      };
    case 'artist_profile':
      return {
        heading: m.sync_artist_profile(),
        text: m.sync_artist_profile_hint(),
        location: both
      };
    case 'cover_changed':
    case 'lyrics_timing':
    case 'file_conflict':
    case 'lyrics_changed': {
      const names = {
        cover_changed: m.sync_cover_changed,
        lyrics_timing: m.lyrics_timing,
        file_conflict: m.sync_file_conflict,
        lyrics_changed: m.sync_lyrics_changed
      };
      return { heading: names[kind](), text: m.sync_conflict_hint(), location: both };
    }
    default: {
      const categories: Record<string, () => string> = {
        metadata: m.sync_what_metadata,
        covers: m.sync_what_covers,
        lyrics: m.sync_what_lyrics
      };
      const what = (categories[item.category] ?? m.sync_what_mixed)();
      const path = item.folder || folderOf(item.library);
      if (reason === 'out_of_space')
        return {
          heading: m.sync_full_title(),
          text: m.sync_full_advice(),
          location: m.sync_only_db()
        };
      if (reason === 'permission_denied')
        return {
          heading: m.sync_denied_title(),
          text: m.sync_denied_text({ path, what }),
          location: m.sync_only_db()
        };
      return {
        heading: reason ? m.sync_pending() + ' · ' + reasonOf({ reason }) : m.sync_pending(),
        text: m.sync_pending_text({ path, what }),
        location: m.sync_only_db()
      };
    }
  }
}

export function decision(item: SyncIssue) {
  if (item.work_id != null) {
    if (
      item.library === 'music' &&
      item.kind === 'ambiguous' &&
      item.category === 'metadata' &&
      item.tracks
    )
      return 'recordings';
    if (item.library === 'music' && item.kind === 'edition') return 'edition';
    if (['conflict', 'changed', 'missing'].includes(item.kind)) return 'album';
  }
  return 'recheck';
}
