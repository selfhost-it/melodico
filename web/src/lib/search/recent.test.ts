import { afterEach, describe, expect, it, vi } from 'vitest';
import { loadRecent, remember, saveRecent } from './recent';

describe('remember', () => {
  it('puts the query first, once whatever its case, and keeps five', () => {
    expect(remember(['b', 'Neon'], ' neon ')).toEqual(['neon', 'b']);
    expect(remember(['a', 'b', 'c', 'd', 'e'], 'f')).toEqual(['f', 'a', 'b', 'c', 'd']);
    expect(remember(['a'], '  ')).toEqual(['a']);
  });
});

describe('loadRecent and saveRecent', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('keep the searches of each user apart, and survive bad data', () => {
    const store = new Map<string, string>();
    vi.stubGlobal('localStorage', {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => void store.set(k, v)
    });
    saveRecent(1, ['neon']);
    expect(loadRecent(1)).toEqual(['neon']);
    expect(loadRecent(2)).toEqual([]);
    store.set('melodico.search.recent.2', '{bad');
    expect(loadRecent(2)).toEqual([]);
    store.set('melodico.search.recent.2', '[1, "a"]');
    expect(loadRecent(2)).toEqual(['a']);
  });
});
