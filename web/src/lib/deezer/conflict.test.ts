import { describe, expect, it } from 'vitest';
import { ApiError } from '../api/errors';
import { m } from '../paraglide/messages';
import { conflictKind, conflictTitle, resumeFrom } from './conflict';

describe('Deezer metadata conflicts', () => {
  it('only treats 409 metadata_conflict as an album decision', () => {
    for (const other of [
      new Error('offline'),
      new ApiError(403, 'metadata_conflict', ''),
      new ApiError(409, 'deezer_disabled', ''),
      new ApiError(502, 'deezer_unreachable', '')
    ])
      expect(conflictKind(other)).toBeUndefined();
    expect(conflictKind(new ApiError(409, 'metadata_conflict', ''))).toBe('metadata');
    const details = { kind: 'edition' };
    expect(conflictKind(new ApiError(409, 'metadata_conflict', '', undefined, details))).toBe(
      'edition'
    );
    expect(conflictTitle('ambiguous')).toBe(m.sync_ambiguous());
    expect(conflictTitle('edition')).toBe(m.sync_edition_title());
    expect(conflictTitle('missing')).toBe(m.sync_removed_title());
    expect(conflictTitle('changed')).toBe(m.sync_conflict_title());
    expect(conflictTitle('untrusted')).toBe(m.deezer_sync_blocked());
  });

  it('never restores track selections or a provider id on an undo link', () => {
    const read = (params: string) => resumeFrom(new URL('https://example.test/?' + params));
    expect(read('deezerAlbum=7&edition=21&mapping=1')).toEqual({
      album: 7,
      edition: 21,
      restore: false
    });
    expect(read('deezerAlbum=7&edition=21&restore=1')).toEqual({
      album: 7,
      edition: undefined,
      restore: true
    });
    for (const value of ['', '-1', '1.2', 'Infinity', '9007199254740992', 'album']) {
      expect(read('deezerAlbum=' + value)).toBeUndefined();
    }
  });
});
