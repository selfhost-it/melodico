import { describe, expect, it } from 'vitest';
import { m } from '../paraglide/messages';
import { getLocale } from '../paraglide/runtime';
import { resolveLocale, setLanguagePreference } from './locale.svelte';

describe('language of the interface', () => {
  it('takes the preference of the user first', () => {
    expect(resolveLocale('en', ['it-IT'])).toBe('en');
    expect(resolveLocale('it', ['en-US'])).toBe('it');
  });

  it('else the first browser language it has', () => {
    expect(resolveLocale('auto', ['fr-FR', 'en-GB', 'it'])).toBe('en');
    expect(resolveLocale('auto', ['IT-ch'])).toBe('it');
  });

  it('else Italian', () => {
    expect(resolveLocale('auto', ['de-DE', 'fr'])).toBe('it');
    expect(resolveLocale('auto', [])).toBe('it');
  });

  it('changes the language of the messages without a reload', () => {
    setLanguagePreference('en');
    expect(getLocale()).toBe('en');
    expect(m.nav_tracks()).toBe('Tracks');
    setLanguagePreference('it');
    expect(m.nav_tracks()).toBe('Brani');
  });
});
