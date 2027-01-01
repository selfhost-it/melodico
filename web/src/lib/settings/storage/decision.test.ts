import { describe, expect, it } from 'vitest';
import { fieldName, fieldValue, keepUnchanged, type Comparison } from './decision';
import { countLabel, estimateLabel, existing, explain, type Estimate } from './estimate';
import { m } from '../../paraglide/messages';

describe('album decision', () => {
  const view: Comparison = {
    revision: '1',
    destination: 'data',
    differences: [
      { pointer: '/album/year', database: 1977, file: 1978 },
      { pointer: '/tracks/1/guests', database: ['One', 'Two'], file: null }
    ]
  };
  const choices = { '/album/year': 'database', '/tracks/1/guests': 'file' } as const;

  it('only carries over reviewed values unchanged on both sides, never a different destination', () => {
    const next = structuredClone(view);
    next.revision = '2';
    expect(keepUnchanged(view, next, choices)).toEqual(choices);
    next.differences[0].file = 1979;
    expect(keepUnchanged(view, next, choices)).toEqual({ '/tracks/1/guests': 'file' });
    next.differences[1].database = ['Three'];
    expect(keepUnchanged(view, next, choices)).toEqual({});
    expect(keepUnchanged(view, { ...view, destination: 'album' }, choices)).toEqual({});
    expect(keepUnchanged(view, { ...view, issue: 'missing' }, choices)).toEqual({});
  });

  it('uses localized labels for shared artist profile fields', () => {
    const artist = m.page_artist() + ' · ';
    expect(fieldName('/artist/name')).toBe(artist + m.author_edit_name());
    expect(fieldName('/artist/biography')).toBe(artist + m.author_bio());
    expect(fieldName('/artist/musicBrainzArtist')).toBe(artist + 'MusicBrainz ID');
  });

  it('names track fields in order and distinguishes an empty choice', () => {
    expect(fieldName('/album/year')).toBe(m.tag_year());
    expect(fieldName('/tracks/1/guests')).toBe(m.tag_track() + ' 2 · ' + m.resolve_guests());
    expect(fieldValue(view.differences[1], 'database')).toBe('One, Two');
    expect(fieldValue(view.differences[1], 'file')).toBe(m.deezer_value_empty());
    expect(
      fieldValue({ pointer: '/album/compilation', database: false, file: true }, 'database')
    ).toBe(m.settings_no());
  });
});

describe('storage estimate', () => {
  const counts = {
    available: 0,
    denied: 0,
    conflicts: 0,
    matching: 0,
    pending: 0,
    instrumental: 8,
    missing: 2,
    bytes: 0
  };
  it('never waits for export confirmation for uncached or instrumental lyrics alone', () => {
    expect(existing(counts)).toBe(0);
    expect(explain(counts)).toContain(m.export_instrumental({ count: '8' }));
  });
  it('gives each local item one unit and labels the right library', () => {
    const estimate: Estimate = {
      category: 'music_lyrics',
      counts: { ...counts, available: 4, matching: 3, conflicts: 1, pending: 1, denied: 2 }
    };
    expect(countLabel(estimate)).toBe(m.tracks_count({ count: 11 }));
    expect(explain(estimate.counts)).toContain(m.export_conflicts({ count: '1' }));
    expect(estimateLabel('audiobook_metadata')).toBe(
      m.lib_audiobooks() + ' · ' + m.storage_metadata()
    );
    expect(estimateLabel('artist_metadata')).toBe(
      m.lib_music() + ' · ' + m.storage_artist_metadata()
    );
    expect(estimateLabel('artist_photos')).toBe(m.lib_music() + ' · ' + m.storage_artist_photos());
    expect(countLabel({ ...estimate, category: 'artist_metadata' })).toBe(
      m.deezer_files({ count: 11 })
    );
    expect(countLabel({ ...estimate, category: 'music_covers' })).toBe(
      m.deezer_files({ count: 11 })
    );
  });
});
