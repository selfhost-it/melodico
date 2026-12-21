import { describe, expect, it } from 'vitest';
import { formatDayTime } from '../i18n/format';
import { refused, scanView, serverLine, setupScan } from './scan';

const run = { id: 3, partial: false, state: 'running', percent: 10, counters: { albums_added: 1 } };

describe('refused', () => {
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
      'Server online · scansione fermata: cartella vuota o non montata'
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
