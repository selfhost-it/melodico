import { describe, expect, it } from 'vitest';
import { comparisons, decisions, groups, type Row } from './recordings';
import { m } from '../../paraglide/messages';

const saved = {
  title: 'One',
  artist: 'Duo',
  album: 'Coast',
  path: '01.mp3',
  disc: 2,
  number: 1,
  duration_ms: 65000,
  recording_id: null,
  release_id: null
};
const pair: Row = {
  track_id: 1,
  can_confirm: true,
  saved,
  current: { ...saved, disc: null },
  reasons: ['disc'],
  group: 'position'
};

describe('reviewing recordings', () => {
  it('groups suggestions only and protects an incompatible pair even in a stale selection', () => {
    const other = { ...pair, track_id: 3, can_confirm: false };
    const rows = [pair, { ...pair, track_id: 2 }, other];
    expect(groups(rows).map((g) => [g.kind, g.rows.length])).toEqual([
      ['position', 2],
      [null, 1]
    ]);
    expect(decisions(rows, { 1: true, 2: undefined, 3: true, 4: true })).toEqual([
      { track_id: 1, same: true }
    ]);
    expect(decisions(rows, { 2: false, 3: false })).toEqual([
      { track_id: 2, same: false },
      { track_id: 3, same: false }
    ]);
  });
  it('explains absent positions, precise duration differences and missing identifiers', () => {
    const fields = comparisons(pair);
    expect(fields.find((f) => f.key === 'disc')).toMatchObject({
      differs: true,
      current: m.recordings_missing()
    });
    expect(fields.find((f) => f.key === 'duration_ms')?.saved).toBe('1:05');
    const absent = { ...saved, duration_ms: null };
    expect(
      comparisons({ ...pair, saved: absent, current: absent, reasons: ['duration'] }).find(
        (f) => f.key === 'duration_ms'
      )
    ).toMatchObject({ differs: true, current: m.recordings_missing() });
    expect(fields.some((f) => f.key === 'recording_id')).toBe(false);
    const other = comparisons({ ...pair, current: { ...saved, duration_ms: 65001 } });
    expect(other.find((f) => f.key === 'duration_ms')?.current).toContain('ms');
  });
});
