import { expect, it } from 'vitest';
import { providerNames } from '../ai/ai';
import { setLanguagePreference } from '../i18n/locale.svelte';
import { serviceCards, type Connection } from './services';

const settings = { deezer: { enabled: true }, openlibrary: { enabled: true } };
const connection: Connection = {
  name: 'oidc',
  variables: ['a', 'b', 'c', 'd'],
  optional_variables: [],
  state: 'ok'
};

it('orders the cards and counts the variables reported by each service', () => {
  setLanguagePreference('it');
  const providers: Connection[] = Object.keys(providerNames)
    .reverse()
    .map((name) => ({
      name,
      state: 'not_configured',
      variables: ['a'],
      optional_variables: name === 'ollama' ? ['b', 'c', 'd'] : []
    }));
  const cards = serviceCards([...providers, connection], settings);
  expect(cards.map((c) => c.title)).toEqual([
    'Authentik (OIDC)',
    'Deezer',
    'Open Library',
    ...Object.values(providerNames)
  ]);
  expect(cards[0]).toMatchObject({
    state: 'ok',
    message: 'Tutto a posto: la connessione è riuscita.',
    detail: '4 variabili'
  });
  for (const card of cards.slice(3)) {
    expect(card).toMatchObject({
      state: 'not_configured',
      message: 'Non usato. Se ti serve, segui la guida.',
      detail: card.id === 'ollama' ? '1 variabile (+3 facoltative)' : '1 variabile'
    });
  }
});

it('reports connection errors and supplies a fallback if the server gives no reason', () => {
  setLanguagePreference('en');
  const item: Connection = { ...connection, state: 'error', optional_variables: ['extra'] };
  expect(serviceCards([item], settings)[0]).toMatchObject({
    state: 'error',
    message: 'The connection failed: check the variables.',
    detail: '4 variables (+1 optional)'
  });
  expect(serviceCards([{ ...item, message: 'offline' }], settings)[0].message).toBe('offline');
});

it('reads the Deezer switch even if the connections request failed', () => {
  setLanguagePreference('en');
  expect(serviceCards([], settings)[0]).toMatchObject({
    state: 'ok',
    message: 'Metadata and covers from the public Deezer catalog.',
    detail: 'No key needed: turn it on below.'
  });
  expect(serviceCards([], { ...settings, deezer: { enabled: false } })[0]).toMatchObject({
    state: 'off',
    message: 'Off: no metadata from Deezer.'
  });
});

it('shows the local Open Library state independently of Deezer and the connection checks', () => {
  setLanguagePreference('en');
  expect(serviceCards([], settings)[1]).toMatchObject({
    id: 'openlibrary',
    state: 'ok',
    message: 'Plot, year and authors of the audiobooks.',
    detail: 'No key needed: turn it on below.'
  });
  const cards = serviceCards([], { ...settings, openlibrary: { enabled: false } });
  expect(cards[0].state).toBe('ok');
  expect(cards[1]).toMatchObject({
    state: 'off',
    message: 'Off: no metadata for the audiobooks.'
  });
});
