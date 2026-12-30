import { describe, expect, it, vi } from 'vitest';
import { AccessChecks, RootCheck, type Report } from './access.svelte';
import { statusOf } from './status';
import type { ServerAdminInfo } from '../settings';

vi.mock('../../api', () => ({ api: {}, body: vi.fn() }));

const readable: Report = {
  preliminary: { root: 'music', checked_at: 10, access: 'appears_writable', reason: null },
  last_probe: null,
  partial: false,
  affected_works: 0,
  problems: []
};
const writable: Report = {
  ...readable,
  last_probe: { checked_at: 15, writable: true, folders_checked: 0, failure: null }
};
const failed: Report = {
  ...readable,
  last_probe: {
    checked_at: 16,
    writable: false,
    folders_checked: 0,
    failure: { stage: 'create', reason: 'permission_denied' }
  }
};

describe('library access', () => {
  it('distinguishes a preliminary check from a successful probe, including partial access', async () => {
    const check = new RootCheck('music');
    for (const [report, state] of [
      [readable, 'untested'],
      [writable, 'ok'],
      [{ ...writable, partial: true, affected_works: 2 }, 'partial'],
      [failed, 'blocked'],
      [
        {
          ...failed,
          last_probe: {
            ...failed.last_probe!,
            failure: { stage: 'create', reason: 'probe_unsupported' }
          }
        },
        'unknown'
      ]
    ] as const) {
      await check.update(Promise.resolve(report), true);
      expect(statusOf(check)).toBe(state);
    }
  });

  it('a change at the root supersedes an earlier success without hiding the time of that test', async () => {
    const check = new RootCheck('music');
    for (const [access, status] of [
      ['read_only', 'readonly'],
      ['unreachable', 'missing'],
      ['unreadable', 'unreadable'],
      ['inconclusive', 'unknown']
    ] as const) {
      await check.update(
        Promise.resolve({ ...writable, preliminary: { ...readable.preliminary, access } }),
        false
      );
      expect(statusOf(check)).toBe(status);
      expect(check.report?.last_probe?.checked_at).toBe(15);
    }
  });

  it('ignores a late preliminary response and an older failed probe independently per root', async () => {
    const checks = new AccessChecks(['music', 'audiobooks']);
    const first = Promise.withResolvers<Report>();
    const second = Promise.withResolvers<Report>();
    const older = checks.music.update(first.promise, false);
    expect(statusOf(checks.music)).toBe('checking');
    const previous = checks.music.update(second.promise, true);
    expect(statusOf(checks.music)).toBe('testing');
    await checks.music.update(Promise.resolve(writable), true);
    first.resolve(readable);
    second.reject(new Error('late'));
    await Promise.all([older, previous]);
    expect(statusOf(checks.music)).toBe('ok');
    expect(checks.audiobooks.report).toBeUndefined();
    await checks.music.update(Promise.reject(new Error('offline')), true);
    expect(statusOf(checks.music)).toBe('unknown');
    expect(checks.music.report?.last_probe).toEqual(writable.last_probe);
  });

  it('shows only permitted, configured roots, including unreachable ones', () => {
    const server = {
      music_dir: null,
      audiobooks_dir: { state: 'not_found', path: '/books' }
    } as ServerAdminInfo;
    expect(new AccessChecks(['music', 'radio']).configured(server)).toEqual([]);
    expect(new AccessChecks(['music', 'audiobooks']).configured(server)).toEqual(['audiobooks']);
  });
});
