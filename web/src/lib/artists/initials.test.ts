import { describe, expect, it } from 'vitest';
import { initials } from './initials';

describe('initials', () => {
  it('takes the first letter of the first two words', () => {
    expect(initials('Mira Sol')).toBe('MS');
    expect(initials('Ivo Petrenko Trio')).toBe('IP');
    expect(initials('odalys')).toBe('O');
    expect(initials('  Élodie   Brûlé ')).toBe('ÉB');
  });

  it('skips words that start with a symbol', () => {
    expect(initials('Sole & Luna')).toBe('SL');
    expect(initials('Nord/Sud')).toBe('N');
    expect(initials('!!!')).toBe('');
  });
});
