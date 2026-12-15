import { baseLocale, locales, overwriteGetLocale, type Locale } from '../paraglide/runtime';

/** The language preference of a user, `language` in `/api/me/prefs`: "auto" follows the browser. */
export type LanguagePref = Locale | 'auto';

/** The language of the interface: the user's preference, else the first browser language we have, else Italian. */
export function resolveLocale(pref: LanguagePref, browser: readonly string[]): Locale {
  if (pref !== 'auto') return pref;
  for (const tag of browser) {
    const found = locales.find((locale) => locale === tag.split('-')[0].toLowerCase());
    if (found) return found;
  }
  return baseLocale;
}

const browserLanguages = () => (typeof navigator === 'undefined' ? [] : navigator.languages);

let current = $state<Locale>(baseLocale);

// The messages ask getLocale() for the language: since it reads state, every message on screen
// follows a change of language without a reload.
overwriteGetLocale(() => current);

function apply(locale: Locale): void {
  current = locale;
  if (typeof document !== 'undefined') document.documentElement.lang = locale;
}

apply(resolveLocale('auto', browserLanguages()));

/** Applies the user's preference, once loaded from the server or changed in the profile. */
export function setLanguagePreference(pref: LanguagePref): void {
  apply(resolveLocale(pref, browserLanguages()));
}
