import { describe, expect, it } from 'vitest';
import { formatDayTime } from '../i18n/format';
import {
  lastScan,
  refused,
  scanView,
  scanWarnings,
  serverLine,
  setupScan,
  warningCounts,
  warningReason
} from './scan';

const run = { id: 3, partial: false, state: 'running', percent: 10, counters: { albums_added: 1 } };

describe('refused', () => {
  it('keeps the full refusal after a successful partial scan', () => {
    const last_full = {
      ...run,
      state: 'failed',
      finished_at: 1_765_100_000,
      music_refusal: { reason: 'too_many_missing' as const, missing: 4, known: 10 }
    };
    const last = { ...run, id: 4, partial: true, state: 'done', finished_at: 1_765_100_100 };
    const state = { last, last_full };
    expect(refused(state)).toBe(true);
    expect(scanView(state)).toEqual({
      running: false,
      last: new Date(1_765_100_000_000),
      ended: 'refused'
    });
  });

  it('tells a scan stopped on an unmounted folder from other ends', () => {
    const error =
      'the music folder seems empty or not mounted (the folder has no audio file; 0 of 12 tracks missing)';
    expect(refused({ last: { ...run, state: 'failed', error } })).toBe(true);
    expect(refused({ last: { ...run, state: 'failed', error: 'database: locked' } })).toBe(false);
    expect(refused({ last: { ...run, state: 'done' } })).toBe(false);
    expect(refused({})).toBe(false);
    expect(refused(undefined)).toBe(false);
  });
});

describe('full scan in Settings', () => {
  const full = { ...run, finished_at: 1_765_100_000 };
  const when = formatDayTime(new Date(1_765_100_000_000));

  it('distinguishes no full result, cancellation, failure and success even during another scan', () => {
    expect(lastScan({ last: { ...full, partial: true, state: 'done' } })).toBe(
      'Nessuna scansione completa finora'
    );
    const last_full = { ...full, state: 'cancelled' };
    expect(lastScan({ last_full, running: run })).toBe(
      'Ultima scansione completa annullata · ' + when
    );
    expect(scanView({ last_full })).toMatchObject({ ended: 'cancelled' });
    expect(lastScan({ last_full: { ...full, state: 'failed', error: 'private' } })).toBe(
      'Ultima scansione completa non riuscita · ' + when + '. Consulta il log del server.'
    );
    expect(lastScan({ last_full: { ...full, state: 'done' } })).toBe(
      'Ultima scansione completa riuscita · ' + when
    );
  });

  it('keeps the count and reason of each library separate', () => {
    const music_refusal = { reason: 'too_many_missing' as const, missing: 400, known: 1000 };
    const audiobooks_refusal = { reason: 'empty' as const, missing: 3, known: 3 };
    const last_full = { ...full, state: 'failed', music_refusal, audiobooks_refusal };
    const warnings = scanWarnings({ last_full });
    expect(warnings.map(warningReason)).toEqual([
      'Musica · Manca più di un quarto dei file',
      'Audiolibri · Cartella senza file audio'
    ]);
    expect(warnings.map(warningCounts)).toEqual([
      'Brani mancanti · 400 su 1.000',
      'File di audiolibri mancanti · 3 su 3'
    ]);
    expect(lastScan({ last_full })).toBe('Ultima scansione completa fermata · ' + when);
  });
});

describe('scanView', () => {
  it('shows when the last scan ended, or that there was none', () => {
    const last = { ...run, state: 'done', percent: 100, finished_at: 1_765_100_000 };
    const at = new Date(1_765_100_000_000);
    expect(scanView({ last })).toEqual({ running: false, last: at, ended: 'done' });
    expect(scanView({})).toEqual({ running: false, last: null, ended: 'done' });
    expect(scanView(undefined)).toEqual({ running: false, last: null, ended: 'done' });
  });

  it('tells a refused or failed scan from one that ended well', () => {
    const last = { ...run, state: 'failed', finished_at: 1_765_100_000, error: 'not mounted (…)' };
    expect(scanView({ last })).toMatchObject({ running: false, ended: 'refused' });
    const failed = { ...last, error: 'database: locked' };
    expect(scanView({ last: failed })).toMatchObject({ running: false, ended: 'failed' });
  });

  it('shows the running scan, and the progress of the events over it', () => {
    expect(scanView({ running: run })).toEqual({ running: true, percent: 10, albumsAdded: 1 });
    const progress = { id: 3, kind: 'scan', percent: 42, counters: { albums_added: 3 } };
    expect(scanView({ running: run }, progress)).toEqual({
      running: true,
      percent: 42,
      albumsAdded: 3
    });
    expect(scanView({}, { id: 4, kind: 'scan', percent: 0 })).toEqual({
      running: true,
      percent: 0,
      albumsAdded: 0
    });
  });
});

describe('serverLine', () => {
  it('gives connection loss priority over progress', () => {
    const view = scanView({}, { id: 1, kind: 'scan', percent: 42 });
    expect(serverLine(false, view)).toBe('Server non raggiungibile');
    expect(serverLine(true, view)).toBe('Server online · scansione in corso, 42%');
  });

  it('distinguishes no scan, success, failure and a folder guard', () => {
    const last = new Date(1_765_100_000_000);
    const when = formatDayTime(last);
    expect(serverLine(true, scanView({}))).toBe('Server online · nessuna scansione finora');
    expect(serverLine(true, { running: false, last, ended: 'done' })).toBe(
      'Server online · scansione ' + when
    );
    expect(serverLine(true, { running: false, last, ended: 'failed' })).toBe(
      'Server online · scansione non riuscita ' + when
    );
    expect(serverLine(true, { running: false, last, ended: 'refused' })).toBe(
      'Server online · scansione fermata per proteggere la libreria'
    );
  });
});

describe('setupScan', () => {
  it('counts the files of the running scan, the events first', () => {
    const counters = { files: 120, files_done: 30, albums_added: 2 };
    expect(setupScan({ running: { ...run, counters } })).toEqual({
      state: 'running',
      percent: 10,
      filesDone: 30,
      files: 120
    });
    const progress = { id: 3, kind: 'scan', percent: 60, counters: { files: 120, files_done: 90 } };
    expect(setupScan({ running: { ...run, counters } }, progress)).toEqual({
      state: 'running',
      percent: 60,
      filesDone: 90,
      files: 120
    });
    expect(setupScan({}, { id: 4, kind: 'scan', percent: 0 })).toEqual({
      state: 'running',
      percent: 0,
      filesDone: 0,
      files: 0
    });
  });

  it('tells how the last scan ended, or that none ran yet', () => {
    const counters = { files: 120, files_done: 120, albums_added: 14 };
    expect(setupScan({ last: { ...run, state: 'done', counters } })).toEqual({
      state: 'done',
      albumsAdded: 14
    });
    expect(setupScan({ last: { ...run, state: 'failed', error: 'x' } })).toEqual({
      state: 'failed'
    });
    expect(setupScan({})).toEqual({ state: 'waiting' });
    expect(setupScan(undefined)).toEqual({ state: 'waiting' });
  });
});

it('keeps watcher warnings separate from the last full result', () => {
  const last_full = { ...run, state: 'done', finished_at: 1_765_100_000 };
  const lost = { reason: 'too_many_missing' as const, missing: 4, known: 10 };
  const last = { ...run, id: 4, partial: true, state: 'failed', music_refusal: lost };
  const state = { last, last_full };
  expect(scanView(state)).toMatchObject({ running: false, ended: 'done' });
  expect(scanWarnings(state)).toEqual([{ library: 'music', refusal: lost, jobId: 4 }]);
  expect(
    scanWarnings({ last_full, last: { ...last, music_refusal: null, audiobooks_refusal: lost } })
  ).toEqual([{ library: 'audiobooks', refusal: lost, jobId: 4 }]);
});

it('retains both partial refusals after a successful scan of another folder', () => {
  const full = { ...run, state: 'done' };
  const lost = { reason: 'too_many_missing' as const, missing: 4, known: 10 };
  const music = { ...run, id: 4, partial: true, state: 'failed', music_refusal: lost };
  const books = { ...run, id: 5, partial: true, state: 'failed', audiobooks_refusal: lost };
  const state = {
    last_full: full,
    last: { ...run, id: 6, partial: true, state: 'done' },
    partial_refusals: [books, music]
  };
  expect(scanWarnings(state)).toEqual([
    { library: 'music', refusal: lost, jobId: 4 },
    { library: 'audiobooks', refusal: lost, jobId: 5 }
  ]);
  expect(scanWarnings(state, false)).toEqual([]);
});

it('retires only the recovered root from active warnings and preserves the full result', () => {
  const lost = { reason: 'too_many_missing' as const, missing: 4, known: 10 };
  const last_full = {
    ...run,
    id: 2,
    state: 'failed',
    music_refusal: lost,
    audiobooks_refusal: lost
  };
  const state = { last_full, music_checked: 3 };
  expect(scanWarnings(state).map((w) => w.library)).toEqual(['audiobooks']);
  expect(scanWarnings({ ...state, audiobooks_checked: 4 })).toEqual([]);
  expect(scanWarnings(state, false)).toHaveLength(2);
});
