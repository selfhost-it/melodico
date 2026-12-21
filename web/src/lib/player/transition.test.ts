import { expect, it } from 'vitest';
import { first, second } from './engine-fixture';
import { OFF, transitionOf } from './playback';

const a = { ...first, album_id: 1 },
  b = { ...second, album_id: 2 };
const prefs = { ...OFF, gapless: true, crossfade: 6 };
it('only fades across known, different albums and tracks', () => {
  expect(transitionOf(a, b, prefs)).toEqual({ fade: 6, gapless: false });
  for (const track of [second, { ...b, album_id: 1 }, { ...b, id: a.id }]) {
    expect(transitionOf(a, track, prefs)).toEqual({ fade: 0, gapless: true });
  }
  expect(transitionOf(first, b, prefs).fade).toBe(0);
  expect(transitionOf(a, b, OFF)).toEqual({ fade: 0, gapless: false });
});
it('limits overlap to half of either track', () => {
  expect(transitionOf({ ...a, duration_ms: 3000 }, b, prefs).fade).toBe(1.5);
  expect(transitionOf(a, { ...b, duration_ms: 5000 }, prefs).fade).toBe(2.5);
});
