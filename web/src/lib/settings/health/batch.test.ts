import { describe, expect, it } from 'vitest';
import { m } from '../../paraglide/messages';
import { completed, currentJob, type Job, progressLabel } from './batch';

const job: Job = {
  id: 3,
  state: 'running',
  error: null,
  finished_at: null,
  counters: {
    total: 40,
    done: 9,
    synced: 1,
    plain: 4,
    instrumental: 1,
    missing: 3,
    kept: 0,
    unusable: 0,
    skipped: 0,
    pending: 0,
    retry_at: 0
  }
};

describe('missing lyrics', () => {
  it('continues from live totals and ignores stale events even after a job is finished', () => {
    const event = {
      id: 3,
      kind: 'lyrics_batch',
      percent: 25,
      counters: { ...job.counters, done: 10, kept: 1 }
    };
    expect(currentJob(job, event)?.counters.done).toBe(10);
    expect(currentJob(job, { ...event, id: 2 })).toEqual(job);
    expect(currentJob(job, { ...event, counters: { total: 40, done: 8 } })).toEqual(job);
    const stopped = { ...job, state: 'cancelled' };
    expect(currentJob(stopped, event)).toEqual(stopped);
    expect(currentJob(stopped, { ...event, id: 4 })?.state).toBe('running');
    expect(currentJob(null, event)?.counters.kept).toBe(1);
  });

  it('keeps the refreshed pending count while subsequent events advance the search', () => {
    const event = {
      id: job.id,
      kind: 'lyrics_batch',
      percent: 22,
      counters: { ...job.counters, pending: 1 }
    };
    expect(currentJob(job, event)?.counters.pending).toBe(0);
    event.counters.done++;
    event.counters.plain++;
    const current = currentJob(job, event);
    expect(current?.counters).toMatchObject({ done: 10, plain: 5, pending: 0 });
    expect(currentJob(job, { ...event, id: job.id + 1 })?.counters.pending).toBe(1);
  });

  it('offers no resume if stopping coincided with the last result', () => {
    const counters = { ...job.counters, done: 40 };
    expect(completed({ ...job, counters })).toBe(false);
    expect(completed({ ...job, state: 'cancelled', counters })).toBe(true);
    expect(completed({ ...job, state: 'failed' })).toBe(false);
  });

  it('distinguishes a disabled provider from a transient failure and a restart', () => {
    const stopped = { ...job, state: 'failed', error: 'LRCLIB unavailable' };
    const tally = { done: '9', total: '40' };
    expect(progressLabel(stopped, false)).toBe(m.batch_turned_off(tally));
    expect(progressLabel(stopped, true)).toBe(m.batch_offline(tally));
    expect(progressLabel({ ...stopped, error: 'interrupted' }, true)).toBe(m.batch_stopped(tally));
    expect(progressLabel(job, true)).toBe(m.batch_running(tally));
  });
});
