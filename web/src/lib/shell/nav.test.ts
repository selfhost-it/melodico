import { afterEach, describe, expect, it, vi } from 'vitest';
import { activeHref, loadOpenGroups, saveOpenGroups } from './nav';

describe('activeHref', () => {
  const links = ['/', '/albums', '/audiobooks/authors', '/audiobooks'];

  it('marks a section and its details, preferring the longest match', () => {
    expect(activeHref('/', links)).toBe('/');
    expect(activeHref('/albums/3', links)).toBe('/albums');
    expect(activeHref('/audiobooks/authors/2', links)).toBe('/audiobooks/authors');
    expect(activeHref('/audiobooks/authors/2', [...links].reverse())).toBe('/audiobooks/authors');
  });

  it('ignores partial segments and matches Home only at the root', () => {
    expect(activeHref('/albumsx', links)).toBeUndefined();
    expect(activeHref('/elsewhere', links)).toBeUndefined();
  });
});

describe('open groups', () => {
  afterEach(() => vi.unstubAllGlobals());
  const defaults = { music: true, audiobooks: true };

  it('remembers each account separately and ignores broken data', () => {
    const store = new Map<string, string>();
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => void store.set(key, value)
    });
    saveOpenGroups(1, { music: false, audiobooks: true });
    expect(loadOpenGroups(1)).toEqual({ music: false, audiobooks: true });
    expect(loadOpenGroups(2)).toEqual(defaults);
    for (const value of ['{', '{"music":"false","audiobooks":false}']) {
      store.set('melodico.nav.groups.2', value);
      expect(loadOpenGroups(2)).toEqual(defaults);
    }
  });

  it('works without storage', () => {
    const denied = () => {
      throw new Error('Storage disabled');
    };
    vi.stubGlobal('localStorage', { getItem: denied, setItem: denied });
    expect(loadOpenGroups(3)).toEqual(defaults);
    expect(() => saveOpenGroups(3, defaults)).not.toThrow();
  });
});
