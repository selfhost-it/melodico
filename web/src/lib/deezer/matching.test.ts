import { describe, expect, it } from 'vitest';
import {
  allTitlesMatch,
  choose,
  deltaOf,
  extrasOf,
  mappingOf,
  methodLabel,
  rowsOf,
  summaryOf,
  tracksLine,
  type Matching
} from './matching';

const file = (
  track_id: number,
  deezer_track_id: number | null,
  method: Matching['files'][number]['method']
) => ({ track_id, name: `${track_id}.flac`, duration: 200, deezer_track_id, method });
const track = (id: number) => ({ id, title: `T${id}`, duration: 200, disc: 1, position: id });

const matching: Matching = {
  revision: 'v1',
  deezer_album_id: 7,
  files: [file(1, 11, 'same_title'), file(2, 12, 'duration_twin'), file(3, null, 'none')],
  tracks: [track(11), track(12), track(13)]
};

describe('rowsOf', () => {
  it('takes the match of the server, or the choice of the user', () => {
    const rows = rowsOf(matching, { 3: { track: 13, method: 'manual' } });
    expect(rows.map((r) => [r.track?.id, r.method])).toEqual([
      [11, 'same_title'],
      [12, 'duration_twin'],
      [13, 'manual']
    ]);
  });
});

describe('mappingOf', () => {
  it('sends each file with the track of its row, null for none', () => {
    const rows = rowsOf(matching, { 1: { track: null, method: 'none' } });
    expect(mappingOf(rows)).toEqual([
      { track_id: 1, deezer_track_id: null },
      { track_id: 2, deezer_track_id: 12 },
      { track_id: 3, deezer_track_id: null }
    ]);
  });
});

describe('choose', () => {
  it('gives a track to one file only', () => {
    const choices = choose(matching, {}, 3, 11);
    expect(rowsOf(matching, choices).map((r) => [r.track?.id, r.method])).toEqual([
      [undefined, 'none'],
      [12, 'duration_twin'],
      [11, 'manual']
    ]);
  });

  it('can leave a file without a track', () => {
    const rows = rowsOf(matching, choose(matching, {}, 1, null));
    expect([rows[0]?.track, rows[0]?.method]).toEqual([undefined, 'manual']);
  });
});

describe('summaryOf and extrasOf', () => {
  it('count the files matched, to check and without a track, and the tracks left', () => {
    const rows = rowsOf(matching, {});
    expect(summaryOf(rows)).toEqual({ matched: 1, check: 1, none: 1 });
    expect(extrasOf(matching, rows).map((t) => t.id)).toEqual([13]);
    const all = rowsOf(matching, choose(matching, choose(matching, {}, 2, 12), 3, 13));
    expect(summaryOf(all)).toEqual({ matched: 3, check: 0, none: 0 });
    expect(extrasOf(matching, all)).toEqual([]);
  });
});

describe('tracksLine', () => {
  it('counts the files matched on their own, to check and without a track', () => {
    const rows = rowsOf(matching, {});
    expect(allTitlesMatch(matching, rows)).toBe(false);
    expect(tracksLine(matching, rows)).toBe(
      '3 file e 3 brani su Deezer: 1 abbinato da solo, 1 da controllare, 1 senza abbinamento'
    );
  });

  it('says when every title matches, and not when a track is left over', () => {
    const same: Matching = {
      ...matching,
      files: [file(1, 11, 'same_title'), file(2, 12, 'same_title'), file(3, 13, 'same_title')]
    };
    expect(allTitlesMatch(same, rowsOf(same, {}))).toBe(true);
    expect(tracksLine(same, rowsOf(same, {}))).toBe('Tutti e 3 i titoli coincidono');
    const extra: Matching = { ...same, tracks: [...same.tracks, track(14)] };
    expect(allTitlesMatch(extra, rowsOf(extra, {}))).toBe(false);
    expect(tracksLine(extra, rowsOf(extra, {}))).toBe(
      '3 file e 4 brani su Deezer: 3 abbinati da soli'
    );
    const chosen = rowsOf(same, choose(same, {}, 1, 11));
    expect(allTitlesMatch(same, chosen)).toBe(false);
  });
});

describe('deltaOf and methodLabel', () => {
  it('say how far the durations are, and how a file got its track', () => {
    expect(deltaOf(200, 200)).toBe('stessa durata');
    expect(deltaOf(200, 203)).toBe('+3 s');
    expect(deltaOf(200, 195)).toBe('−5 s');
    expect(methodLabel('duration_twin')).toBe('Durata uguale a più brani');
    expect(methodLabel('manual')).toBe('Scelto da te');
  });
});
