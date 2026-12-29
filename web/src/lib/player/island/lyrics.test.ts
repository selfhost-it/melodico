import { describe, expect, it } from 'vitest';
import { currentLine } from './lyrics';

describe('currentLine', () => {
  const lines = [{ start: 1300 }, { start: 2000 }, { start: 4500 }];

  it('leaves the intro and untimed text unmarked', () => {
    expect(currentLine(lines, 1.299)).toBe(-1);
    expect(currentLine([], 0)).toBe(-1);
    expect(currentLine([{ start: null }, { start: null }], 8)).toBe(-1);
  });

  it('includes the exact start and follows both forward and backward seeks', () => {
    expect(currentLine(lines, 1.3)).toBe(0);
    expect(currentLine(lines, 4.5)).toBe(2);
    expect(currentLine(lines, 60)).toBe(2);
    expect(currentLine(lines, 2.5)).toBe(1);
    expect(currentLine(lines, 0)).toBe(-1);
  });

  it('selects the final line when start times coincide', () => {
    const simultaneous = [{ start: 0 }, { start: 0 }, { start: 500 }];
    expect(currentLine(simultaneous, 0)).toBe(1);
  });
});
