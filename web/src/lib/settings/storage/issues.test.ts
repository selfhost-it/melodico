import { describe, expect, it } from 'vitest';
import { m } from '../../paraglide/messages';
import { schemaProblem, describe as label, decision, titleOf } from './issueText';
import type { SyncIssue } from './issues';

const row: SyncIssue = {
  id: 1,
  kind: 'conflict',
  title: 'Example',
  creator: 'Artist',
  folder: 'Record',
  library: 'music',
  work_id: 7,
  detected_at: 5,
  pending: 1,
  ignored_at: null,
  resolved_at: null,
  detail: '/album/year',
  reason: null,
  category: 'metadata',
  before: null,
  after: null
};

describe('sync problems', () => {
  it('only shows field paths and translated types, never raw invalid JSON or unchecked property names', () => {
    expect(schemaProblem('expected integer at /tracks/3/year/value, found string')).toBe(
      m.sync_schema_text({
        field: 'tracks[3].year.value',
        expected: m.sync_type_number(),
        found: m.sync_type_text()
      })
    );
    expect(schemaProblem('expected string at /album/title/value')).toContain('album.title.value');
    expect(schemaProblem('expected string at /album/title/SECRET value')).toBe(
      m.sync_schema_invalid()
    );
    expect(schemaProblem('invalid JSON: SECRET')).toBe(m.sync_schema_invalid());
    expect(schemaProblem('document exceeds the size limit')).toBe(m.sync_schema_large());
  });
  it('distinguishes a local correction, missing file and future format', () => {
    expect(label(row, true).text).toContain(m.tag_year());
    expect(label(row, false).text).toBe(m.sync_conflict_text());
    expect(decision({ ...row, kind: 'missing' })).toBe('album');
    expect(decision({ ...row, kind: 'future' })).toBe('recheck');
    expect(label({ ...row, kind: 'future', detail: '4' }, false).text).toBe(
      m.sync_version_text({ file: 4, server: 2 })
    );
    expect(decision({ ...row, kind: 'edition' })).toBe('edition');
    const book: SyncIssue = { ...row, library: 'audiobooks', detail: '/audiobook/authors' };
    expect(decision(book)).toBe('album');
    expect(label(book, true).text).toContain(m.openlibrary_field_authors());
    expect(decision({ ...book, kind: 'edition' })).toBe('recheck');
    expect(label({ ...book, kind: 'future', detail: '4' }, false).text).toBe(
      m.sync_version_text({ file: 4, server: 1 })
    );
  });
  it('identifies unresolved artist versions independently of album edits', () => {
    const picture = { ...row, kind: 'artist_photo' };
    expect(label(picture, false).text).toBe(m.sync_artist_photo_hint());
    expect(decision(picture)).toBe('recheck');
    const item = { ...row, kind: 'artist_profile' };
    expect(label(item, false).text).toBe(m.sync_artist_profile_hint());
    expect(titleOf(item)).toBe('Artist');
    expect(decision(item)).toBe('recheck');
  });
  it('keeps shared artist alerts outside album comparisons and identifies pending writes', () => {
    const shared = { ...row, kind: 'shared_profile', detail: 'artist.json' };
    expect(label(shared, true)).toEqual({
      heading: m.sync_shared_profile(),
      text: m.sync_shared_hint()
    });
    expect(decision(shared)).toBe('recheck');
    expect(titleOf(shared)).toBe('Artist · artist.json');
    expect(titleOf({ ...shared, creator: '' })).toBe('Example · artist.json');
    const photo = { ...shared, kind: 'shared_photo', detail: 'artist.jpg' };
    const pending = label({ ...photo, reason: 'permission_denied' }, false);
    expect(pending.heading).toBe(m.sync_shared_photo());
    expect(pending.location).toContain(m.storage_why_denied());
    expect(decision(photo)).toBe('recheck');
  });
  it('keeps disk, mount and write errors distinct', () => {
    const access = { ...row, kind: 'access' };
    expect(label({ ...access, reason: 'io' }, false).heading).toContain(m.storage_why_io());
    expect(label({ ...access, reason: 'permission_denied' }, false).heading).toBe(
      m.sync_denied_title()
    );
    expect(label({ ...row, kind: 'pending' }, false).text).toBe(
      m.sync_pending_text({ path: row.folder, what: m.sync_what_metadata() })
    );
    const root = { ...row, kind: 'root', work_id: null };
    expect(label({ ...root, reason: 'out_of_space' }, false).heading).toBe(m.sync_full_title());
    expect(label({ ...root, reason: 'missing' }, false).heading).toBe(m.sync_root_title());
    expect(label({ ...root, reason: 'read_only_mount' }, false).heading).toBe(
      m.sync_readonly_title()
    );
  });
});
