import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '../api/errors';
import { setLanguagePreference } from '../i18n/locale.svelte';
import {
  brokenLink,
  codeMessage,
  failureMessage,
  loadRetryAt,
  nextPage,
  saveRetryAt,
  waitLabel,
  waitOf
} from './failures';

describe('failureMessage', () => {
  it('tells a network error and a proxy without its server as "not reachable"', () => {
    setLanguagePreference('it');
    const offline = 'Server non raggiungibile. Controlla la connessione e riprova.';
    expect(failureMessage(new TypeError('Failed to fetch'))).toBe(offline);
    expect(failureMessage(new ApiError(502, 'internal', 'Bad Gateway'))).toBe(offline);
  });

  it('tells how long a 429 asks to wait', () => {
    setLanguagePreference('it');
    const limited = new ApiError(429, 'too_many_attempts', 'wait', 42);
    expect(waitOf(limited)).toBe(42);
    expect(failureMessage(limited)).toBe(
      'Troppi tentativi. Per sicurezza, riprova tra 42 secondi.'
    );
    expect(waitOf(new ApiError(429, 'too_many_attempts', 'wait'))).toBe(30);
    // A wait of a minute or more is told in minutes, rounded up.
    expect(failureMessage(new ApiError(429, 'too_many_attempts', 'wait', 883))).toBe(
      'Troppi tentativi. Per sicurezza, riprova tra circa 15 minuti.'
    );
    expect(waitLabel(59)).toBe('Attendi 59 secondi');
    expect(waitLabel(60)).toBe('Attendi circa 1 minuto');
    expect(waitLabel(61)).toBe('Attendi circa 2 minuti');
    setLanguagePreference('en');
    expect(failureMessage(new ApiError(429, 'too_many_attempts', 'wait', 900))).toBe(
      'Too many attempts. For your safety, try again in about 15 minutes.'
    );
    expect(waitLabel(300)).toBe('Wait about 5 minutes');
    expect(waitOf(new ApiError(401, 'invalid_credentials', 'no'))).toBe(0);
  });

  it('gives the text of a known code, and a generic one for the others', () => {
    setLanguagePreference('en');
    expect(failureMessage(new ApiError(401, 'invalid_credentials', 'no'))).toBe(
      'Wrong username or password.'
    );
    expect(codeMessage('oidc_denied')).toBe('The identity provider did not let you into melodico.');
    expect(codeMessage('toString')).toBe('Something went wrong.');
    expect(failureMessage(new ApiError(403, 'cross_origin', 'no'))).toBe(
      'The request does not come from a page of melodico.'
    );
    expect(codeMessage('oidc_no_account')).toBe(
      'There is no account for this email: ask the administrator.'
    );
    setLanguagePreference('it');
    expect(codeMessage('oidc_no_account')).toBe(
      'Non c’è un account per questa email: chiedi all’amministratore.'
    );
  });
});

describe('brokenLink', () => {
  it('tells the answers of a link that does not work', () => {
    expect(brokenLink(new ApiError(410, 'link_expired', 'expired'))).toBe(true);
    expect(brokenLink(new ApiError(404, 'link_not_found', 'none'))).toBe(true);
    expect(brokenLink(new ApiError(422, 'weak_password', 'weak'))).toBe(false);
    expect(brokenLink(new TypeError('Failed to fetch'))).toBe(false);
  });
});

describe('nextPage', () => {
  it('keeps a path of this site and drops anything else', () => {
    expect(nextPage('/artists?sort=name')).toBe('/artists?sort=name');
    expect(nextPage(null)).toBe('/');
    expect(nextPage('https://evil.example')).toBe('/');
    expect(nextPage('//evil.example')).toBe('/');
    expect(nextPage('/\\evil.example')).toBe('/');
    expect(nextPage('/\t/evil.example')).toBe('/');
    expect(nextPage('/\n/evil.example')).toBe('/');
    expect(nextPage('//[')).toBe('/');
    expect(nextPage('/%2F/evil.example')).toBe('/%2F/evil.example');
  });

  it('opens Home when the destination contains a broken escape', () => {
    expect(nextPage('/albums/100%')).toBe('/');
  });

  it.each([
    '/login',
    '/login/?next=/artists',
    '/%6Cogin',
    '/artists/../login',
    '/reset-password',
    '/reset-password/sample#form',
    '/setup'
  ])('opens Home instead of the auth destination %s', (next) => {
    expect(nextPage(next)).toBe('/');
  });
});

describe('saveRetryAt and loadRetryAt', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('keep the end of a wait in this browser, and forget one past', () => {
    const store = new Map<string, string>();
    vi.stubGlobal('localStorage', {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => void store.set(k, v),
      removeItem: (k: string) => void store.delete(k)
    });
    expect(loadRetryAt()).toBe(0);
    const at = Date.now() + 60_000;
    saveRetryAt(at);
    expect(loadRetryAt()).toBe(at);
    saveRetryAt(0);
    expect(loadRetryAt()).toBe(0);
    store.set('melodico.login.retry-at', 'bad');
    expect(loadRetryAt()).toBe(0);
  });
});
