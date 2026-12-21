import { expect, it } from 'vitest';
import type { Prefs } from '../shell/session';
import { OFF, gainOf, playbackOf, wanted } from './playback';
import { first } from './engine-fixture';

const tags = { track_gain: -6.02, track_peak: 0.5, album_gain: -3.01, album_peak: 0.7 };
it.each([
  ['off', {}, 1],
  ['album', {}, 0.707],
  ['track', {}, 0.5],
  ['track', { track_peak: null }, 0.5],
  ['album', { album_gain: null }, 0.5],
  ['track', { track_gain: null }, 0.707],
  ['track', { track_gain: 9 }, 2],
  ['track', { track_gain: 9, track_peak: null }, 1],
  ['track', { track_gain: Infinity }, 1],
  ['album', { track_gain: null, album_gain: null }, 1]
] as const)('gain in %s with %j gives %s', (mode, overrides, expected) => {
  expect(gainOf({ ...first, replay_gain: { ...tags, ...overrides } }, mode)).toBeCloseTo(
    expected,
    3
  );
});
it('leaves untagged tracks alone', () => expect(gainOf(first, 'album')).toBe(1));
it('needs preferences before enabling Web Audio', () => {
  expect(playbackOf()).toBe(OFF);
  expect(wanted(OFF)).toBe(false);
  const p = playbackOf({ replay_gain: 'album', gapless: true, crossfade: 3 } as Prefs);
  expect(p).toEqual({ gain: 'album', gapless: true, crossfade: 3 });
  expect(wanted(p)).toBe(true);
});
