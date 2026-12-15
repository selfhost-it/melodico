import { describe, expect, it } from 'vitest';
import { serious } from './violations';

describe('serious', () => {
  it('keeps only serious and critical violations', () => {
    const found = [
      { id: 'a', impact: 'minor' },
      { id: 'b', impact: 'serious' },
      { id: 'c', impact: 'moderate' },
      { id: 'd', impact: 'critical' },
      { id: 'e', impact: null },
      { id: 'f' }
    ];
    expect(serious(found).map((v) => v.id)).toEqual(['b', 'd']);
  });
});
