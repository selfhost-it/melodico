import { describe, expect, it } from 'vitest';
import { setLanguagePreference } from './locale.svelte';
import { artistName } from './names';

describe('artistName', () => {
  it('says "Various Artists" in the language of the user', () => {
    setLanguagePreference('it');
    expect(artistName('Various Artists')).toBe('Artisti vari');
    expect(artistName(' various  ARTISTS ')).toBe('Artisti vari');
    setLanguagePreference('en');
    expect(artistName('Various Artists')).toBe('Various Artists');
    setLanguagePreference('it');
  });

  it('leaves every other name as it is', () => {
    expect(artistName('Pittori')).toBe('Pittori');
    expect(artistName('Various Artists Band')).toBe('Various Artists Band');
    expect(artistName(null)).toBeNull();
    expect(artistName(undefined)).toBeUndefined();
  });
});
