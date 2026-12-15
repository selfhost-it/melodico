import { describe, expect, it } from 'vitest';
import { contrast, over, parseColor } from './contrast';

describe('contrast', () => {
  it('gives 21 for black on white and 1 for a color on itself', () => {
    expect(contrast(parseColor('#000000'), parseColor('#ffffff'))).toBeCloseTo(21, 5);
    expect(contrast(parseColor('#919199'), parseColor('#919199'))).toBe(1);
  });

  it('matches a known ratio', () => {
    // #767676 on white is the classic 4.54:1.
    expect(contrast(parseColor('#767676'), parseColor('#FFFFFF'))).toBeCloseTo(4.54, 2);
  });

  it('paints a translucent color over an opaque one', () => {
    const c = over(parseColor('rgba(255, 255, 255, 0.5)'), parseColor('#000000'));
    expect(c).toEqual({ r: 127.5, g: 127.5, b: 127.5, a: 1 });
  });

  it('rejects colors it does not understand', () => {
    expect(() => parseColor('red')).toThrow(/unsupported/);
  });
});
