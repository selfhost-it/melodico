import { describe, expect, it } from 'vitest';
import { canRestore, restoreOutcome } from './restore';

const file = 'melodico-20261218-0400.db';
const job = { id: 8, file, bootId: 'original' };
const failed = { kind: 'restore', id: 8, state: 'failed' };

describe('server restore', () => {
  it('requires a completed snapshot', () => {
    expect(canRestore(null)).toBe(false);
    expect(canRestore(undefined)).toBe(false);
    expect(canRestore({ file, at: 1797566400 })).toBe(true);
  });

  it('reacts only to the requested job and waits for a restart after preparation', () => {
    expect(restoreOutcome(job, failed)).toBe('failed');
    expect(restoreOutcome({ ...job, id: 9 }, failed)).toBe('waiting');
    expect(restoreOutcome(job, { ...failed, state: 'done' })).toBe('waiting');
  });

  it('waits across a reconnect to the same process, even if it restored that name before', () => {
    const server = { boot_id: job.bootId, restored_from: null };
    expect(restoreOutcome(job, undefined, server)).toBe('waiting');
    expect(restoreOutcome(job, undefined, { ...server, restored_from: file })).toBe('waiting');
  });

  it('requires the selected snapshot at the next start', () => {
    const after = (restored_from: string | null) =>
      restoreOutcome(job, undefined, { boot_id: 'next', restored_from });
    expect(after(file)).toBe('restored');
    expect(after('melodico-20261218-0401.db')).toBe('unchanged');
    expect(after(null)).toBe('unchanged');
  });

  it('recovers a missed failure or cancellation only for this job on the original process', () => {
    const server = { boot_id: job.bootId };
    const status = (state: string) => restoreOutcome(job, { id: job.id, state }, server);
    expect(status('queued')).toBe('waiting');
    expect(status('running')).toBe('waiting');
    expect(status('done')).toBe('waiting');
    expect(status('failed')).toBe('failed');
    expect(status('cancelled')).toBe('failed');
    expect(restoreOutcome(job, { ...failed, id: 9 }, server)).toBe('waiting');
    expect(restoreOutcome(job, failed, { boot_id: 'next', restored_from: file })).toBe('restored');
  });
});
