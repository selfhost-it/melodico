import { expect, it } from 'vitest';
import { nextShown } from './detail-bar';

it('measures from the top bar and keeps both boundary positions stable', () => {
  for (const edge of [0, 64, 100]) {
    const distances = [71, 72, 111, 112, 113];
    expect(distances.map((d) => nextShown(edge + d, edge, false))).toEqual([
      true,
      false,
      false,
      false,
      false
    ]);
    expect(distances.map((d) => nextShown(edge + d, edge, true))).toEqual([
      true,
      true,
      true,
      true,
      false
    ]);
  }
});
