import { setLanguagePreference } from '../../i18n/locale.svelte';
import { ApiError } from '../../api/errors';
import { it, expect } from 'vitest';
import type { Panel } from '../cover';
import {
  atLimit,
  genOff,
  usageText,
  generationError,
  availability,
  caption,
  imageLabel,
  initial,
  preview,
  select
} from './panel';

setLanguagePreference('it');

const now = new Date(2026, 11, 19, 21);
const first = { source: 'ai', id: 1, hash: 'a', created_at: +now / 1000 };
const second = { ...first, id: 2, source: 'upload' };
const newest = { ...first, id: 3 };
const images = [newest, second, first];
const panel: Panel = {
  cover_kind: 'ai',
  cover_id: 1,
  images,
  usage: { used: 1, limit: 10 },
  collage: []
};

it('opens on the active image and selects the most recent of a different kind', () => {
  const start = initial(panel);
  expect(start).toEqual({ src: 'ai', sel: 1 });
  expect(select('ai', images, 1)).toEqual(start);
  expect(select('upload', images, 1).sel).toBe(2);
  expect(select('ai', images, 2).sel).toBe(3);
  expect(initial({ ...panel, cover_kind: 'collage', cover_id: null }).src).toBe('auto');
  expect(initial({ ...panel, cover_id: null }).sel).toBe(3);
  expect(select('ai', [second, first], 3).sel).toBe(1);
  expect(select('upload', [first], 2).sel).toBeUndefined();
});

it('applies only valid changed selections when idle', () => {
  const current = preview(panel, initial(panel), false);
  expect(current.appliedHere).toBe(true);
  expect(current.canApply).toBe(false);
  expect(current.note).toBe('Questa è già la copertina della playlist.');
  expect(preview(panel, { src: 'auto' }, false).canApply).toBe(true);
  expect(preview(panel, { src: 'auto' }, true).canApply).toBe(false);
  expect(preview(panel, { src: 'upload', sel: 1 }, false).canApply).toBe(false);
  expect(preview(panel, { src: 'ai', sel: 3 }, true).canApply).toBe(false);
  const chosen = preview(panel, { src: 'ai', sel: 3 }, false);
  expect(chosen.canApply).toBe(true);
  expect(chosen.image).toEqual(newest);
  expect(chosen.note).toBe('La copertina della playlist cambia solo quando confermi.');
});
it('labels previews and history, including the active image', () => {
  expect(caption('auto', undefined, now)).toBe('Anteprima · copertina automatica');
  expect(caption('upload', undefined, now)).toBe('Nessun file scelto');
  expect(caption('upload', second, now)).toBe('Anteprima · caricata adesso');
  expect(caption('ai', first, now)).toBe('Anteprima · creata adesso');
  expect(imageLabel(first, 'ieri', true)).toBe('Copertina creata con l’AI ieri, in uso');
  expect(imageLabel(second, 'adesso', false)).toBe('Immagine caricata adesso');
});
it('explains missing permission before a missing image provider', () => {
  expect(availability(false, false)).toBe('permission');
  expect(availability(false, true)).toBe('permission');
  expect(availability(true, false)).toBe('provider');
  expect(availability(true, true)).toBe('available');
});

it('checks the daily limit including a disabled budget, with singular and plural usage', () => {
  const usage = { used: 3, limit: 10 };
  expect(usageText(usage)).toBe('Oggi: 3 di 10 immagini');
  expect(usageText({ used: 0, limit: 1 })).toBe('Oggi: 0 di 1 immagine');
  expect(usageText({ used: 1, limit: 1 })).toBe('Oggi hai usato l’immagine prevista');
  expect(usageText({ used: 10, limit: 10 })).toBe('Oggi hai usato tutte le 10 immagini');
  expect(atLimit(usage)).toBe(false);
  for (const limit of [0, 10]) {
    expect(atLimit({ used: limit, limit })).toBe(true);
    expect(genOff('night', false, { used: limit, limit })).toBe(true);
  }
  expect(genOff('night', false, usage)).toBe(false);
  expect(genOff('night', true, usage)).toBe(true);
  expect(genOff('  ', false, usage)).toBe(true);
});

it('explains disabled image generation and groups both counts in each language', () => {
  const off = { used: 0, limit: 0 };
  const usage = { used: 1500, limit: 2000 };
  expect(usageText(off)).toBe('La generazione di immagini è disattivata.');
  expect(usageText(usage)).toBe('Oggi: 1.500 di 2.000 immagini');
  setLanguagePreference('en');
  try {
    expect(usageText(off)).toBe('Image generation is disabled.');
    expect(usageText(usage)).toBe('Today: 1,500 of 2,000 images');
  } finally {
    setLanguagePreference('it');
  }
});

it('distinguishes provider details and the two limits', () => {
  const failure = (reason: string) =>
    generationError(new ApiError(502, 'provider_error', '', undefined, { reason }));
  expect(failure('invalid_key').title).toContain('chiave');
  expect(failure('refused').title).toContain('rifiutata');
  expect(failure('timeout').text).toContain('2 minuti');
  for (const reason of ['quota', 'invalid_output', 'rate_limited', 'unavailable', 'other']) {
    expect(failure(reason).title).toEqual(generationError(new Error()).title);
  }
  const limit = (scope: string) => generationError(new ApiError(429, 'ai_' + scope + '_limit', ''));
  expect(limit('server').title).toBe(limit('user').title);
  expect(limit('server').text).not.toBe(limit('user').text);
  expect(limit('user').text).toContain('domani');
});
