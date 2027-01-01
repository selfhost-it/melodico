import { describe, expect, it, vi } from 'vitest';
import { changedCategories, storageChange, type Storage } from './destinations';
import { StorageDraft } from './draft.svelte';
import { saveSettings } from '../settings';

vi.mock('../settings', () => ({ saveSettings: vi.fn() }));

const original: Storage = {
  music: {
    metadata: 'album',
    covers: 'album',
    lyrics: 'data',
    artist_metadata: 'data',
    artist_photos: 'album'
  },
  audiobooks: { metadata: 'data', covers: 'album' }
};

describe('library destinations', () => {
  it('only patches choices changed since the latest settings refresh', () => {
    const draft = new StorageDraft();
    draft.select({ library: 'music', category: 'covers', destination: 'data' }, 'album');
    draft.select({ library: 'music', category: 'lyrics', destination: 'album' }, 'data');
    draft.select({ library: 'audiobooks', category: 'metadata', destination: 'album' }, 'data');
    const changed = changedCategories(original, draft.changes, ['music', 'audiobooks']);
    expect(storageChange(changed)).toEqual({
      music: { covers: 'data', lyrics: 'album' },
      audiobooks: { metadata: 'album' }
    });
    const refreshed: Storage = { ...original, music: { ...original.music, lyrics: 'album' } };
    expect(storageChange(changedCategories(refreshed, draft.changes, ['music']))).toEqual({
      music: { covers: 'data' }
    });
    draft.select({ library: 'music', category: 'covers', destination: 'album' }, 'album');
    expect(changedCategories(refreshed, draft.changes, ['music'])).toEqual([]);
  });

  it('keeps individual artist choices independent from album choices and hidden libraries', () => {
    const draft = new StorageDraft();
    draft.select({ library: 'music', category: 'artist_photos', destination: 'data' }, 'album');
    draft.select({ library: 'music', category: 'artist_metadata', destination: 'album' }, 'data');
    expect(storageChange(changedCategories(original, draft.changes, ['music']))).toEqual({
      music: { artist_photos: 'data', artist_metadata: 'album' }
    });
    expect(changedCategories(original, draft.changes, ['audiobooks'])).toEqual([]);
  });

  it('excludes music-only categories from audiobooks and changes to a missing library', () => {
    expect(
      changedCategories(
        original,
        [
          { library: 'audiobooks', category: 'lyrics', destination: 'album' },
          { library: 'audiobooks', category: 'artist_metadata', destination: 'album' },
          { library: 'audiobooks', category: 'artist_photos', destination: 'data' },
          { library: 'music', category: 'covers', destination: 'data' }
        ],
        ['audiobooks']
      )
    ).toEqual([]);
  });

  it('preserves the draft on failure, prevents duplicate saves and clears only after success', async () => {
    const draft = new StorageDraft();
    draft.select({ library: 'music', category: 'covers', destination: 'data' }, 'album');
    const pending = Promise.withResolvers<boolean>();
    vi.mocked(saveSettings).mockReturnValueOnce(pending.promise).mockResolvedValueOnce(true);
    const first = draft.save(draft.changes);
    expect(draft.saving).toBe(true);
    expect(await draft.save(draft.changes)).toBe(false);
    expect(saveSettings).toHaveBeenCalledTimes(1);
    expect(saveSettings).toHaveBeenCalledWith({ storage: { music: { covers: 'data' } } });
    pending.resolve(false);
    expect(await first).toBe(false);
    expect(draft.saving).toBe(false);
    expect(draft.changes).toHaveLength(1);
    expect(await draft.save(draft.changes)).toBe(true);
    expect(draft.changes).toEqual([]);
  });
});
