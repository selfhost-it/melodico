import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError, live, queryClient } from '../api';
import { applyEvent } from '../api/events.svelte';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { CATALOG_JOB, catalogKey, catalogUpdate, updateCatalog } from './update';

const post = vi.hoisted(() => vi.fn());
vi.mock('../api', async (original) => ({
  ...(await original<typeof import('../api')>()),
  api: { POST: post }
}));

beforeEach(() => {
  live.jobs = {};
  live.ended = {};
  post.mockReset();
});

describe('catalogUpdate', () => {
  it('shows the progress of an update running', () => {
    const progress = { id: 3, kind: CATALOG_JOB, percent: 40, counters: { stations: 20000 } };
    expect(catalogUpdate(progress)).toEqual({ state: 'running', percent: 40, stations: 20000 });
    expect(catalogUpdate({ id: 3, kind: CATALOG_JOB, percent: 0 })).toEqual({
      state: 'running',
      percent: 0,
      stations: 0
    });
  });

  it('tells a failed update, and nothing once one ended well', () => {
    expect(catalogUpdate(undefined, { id: 3, kind: CATALOG_JOB, state: 'failed' })).toEqual({
      state: 'failed'
    });
    expect(catalogUpdate(undefined, { id: 3, kind: CATALOG_JOB, state: 'done' })).toEqual({
      state: 'idle'
    });
    expect(catalogUpdate()).toEqual({ state: 'idle' });
  });

  it('shows the update the server says runs, until its end', () => {
    const running = { id: 7, percent: 40, counters: { stations: 20000 } };
    expect(catalogUpdate(undefined, undefined, running)).toEqual({
      state: 'running',
      percent: 40,
      stations: 20000
    });
    // An older end changes nothing; its own end, before the server is asked again, does.
    const before = { id: 6, kind: CATALOG_JOB, state: 'failed' };
    expect(catalogUpdate(undefined, before, running).state).toBe('running');
    const end = { id: 7, kind: CATALOG_JOB, state: 'done' };
    expect(catalogUpdate(undefined, end, running)).toEqual({ state: 'idle' });
    // Its events win: they are newer.
    const progress = { id: 7, kind: CATALOG_JOB, percent: 60, counters: { stations: 30000 } };
    expect(catalogUpdate(progress, undefined, running)).toEqual({
      state: 'running',
      percent: 60,
      stations: 30000
    });
  });
});

describe('updateCatalog', () => {
  it('shows the update running from its start, until its end', async () => {
    live.ended[CATALOG_JOB] = { id: 1, kind: CATALOG_JOB, state: 'failed' };
    post.mockResolvedValue({ data: { job_id: 2 } });
    await updateCatalog();
    expect(post).toHaveBeenCalledWith('/api/admin/radio/catalog');
    expect(catalogUpdate(live.jobs[CATALOG_JOB], live.ended[CATALOG_JOB]).state).toBe('running');
    applyEvent('job.finished', { id: 2, kind: CATALOG_JOB, state: 'done' });
    expect(catalogUpdate(live.jobs[CATALOG_JOB], live.ended[CATALOG_JOB]).state).toBe('idle');
  });

  it('keeps an update that ended before the answer ended', async () => {
    post.mockImplementation(async () => {
      applyEvent('job.finished', {
        id: 4,
        kind: CATALOG_JOB,
        state: 'failed',
        error: 'unreachable'
      });
      return { data: { job_id: 4 } };
    });
    await updateCatalog();
    expect(live.jobs[CATALOG_JOB]).toBeUndefined();
    expect(catalogUpdate(live.jobs[CATALOG_JOB], live.ended[CATALOG_JOB]).state).toBe('failed');
  });

  it('keeps the progress that came before the answer', async () => {
    const progress = { id: 5, kind: CATALOG_JOB, percent: 10, counters: { stations: 5000 } };
    post.mockImplementation(async () => {
      applyEvent('job.progress', progress);
      return { data: { job_id: 5 } };
    });
    await updateCatalog();
    expect(live.jobs[CATALOG_JOB]).toEqual(progress);
  });

  it('starts no second update while one runs, and asks the server for it', async () => {
    const invalidate = vi.spyOn(queryClient, 'invalidateQueries');
    post.mockRejectedValue(new ApiError(409, 'job_running', 'running'));
    await updateCatalog();
    expect(live.jobs[CATALOG_JOB]).toBeUndefined();
    expect(toasts.at(-1)?.message).toBe(m.settings_job_running());
    expect(invalidate).toHaveBeenCalledWith({ queryKey: catalogKey });
    invalidate.mockRestore();
  });
});
