import { describe, expect, it } from 'vitest';
import { contrast, over, parseColor } from '../../styles/contrast';
import { averageColor, panelTint } from './tint';

describe('panelTint', () => {
  it('keeps a dark cover unchanged', () => {
    expect(panelTint('#162031')).toBe('#162031');
  });

  const bright = ['#e0e0e0', '#6b6b6b', '#7f7f7f', '#585858', '#ffffff', '#00ff00'];
  it.each(bright)('darkens %s for muted text', (hex) => {
    const tint = panelTint(hex);
    expect(tint).not.toBe(hex);
    const top = over({ ...parseColor(tint!), a: 0.55 }, parseColor('#15151b'));
    expect(contrast(parseColor('#a1a1aa'), top)).toBeGreaterThanOrEqual(4.5);
    const [r, g, b] = [top.r, top.g, top.b].map(Math.round);
    expect(contrast(parseColor('#a1a1aa'), { r, g, b, a: 1 })).toBeGreaterThanOrEqual(4.5);
  });

  it.each([undefined, null, '#123', '#12345z', 'red', 'ffffff'])('rejects %s', (hex) => {
    expect(panelTint(hex)).toBeNull();
  });
});

describe('averageColor', () => {
  it('averages visible pixels, including half-opaque ones', () => {
    const pixels = new Uint8ClampedArray([255, 0, 12, 255, 0, 22, 8, 128, 12, 30, 60, 127]);
    expect(averageColor(pixels)).toBe('#800b0a');
  });

  it('returns no color for a transparent image', () => {
    expect(averageColor(new Uint8ClampedArray([255, 12, 6, 0]))).toBeNull();
  });
});
