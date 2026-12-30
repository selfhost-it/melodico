import type { JobProgress } from '../../api/events.svelte';
import type { components } from '../../api/schema';
import { formatDayTime, formatNumber } from '../../i18n/format';
import { m } from '../../paraglide/messages';

export type Job = components['schemas']['LyricsBatch'];
export type Plan = components['schemas']['LyricsSummary'];

/** Ignore late progress from a previous run or from before the last snapshot. */
export function currentJob(saved?: Job | null, event?: JobProgress): Job | null {
  const values = event?.counters;
  if (!event || !values?.total || event.id < (saved?.id ?? 0)) return saved ?? null;
  if (saved && saved.id === event.id) {
    if (saved.state !== 'running' || values.done < saved.counters.done) return saved;
  }
  // A folder recheck can publish files without advancing this job. Only
  // the status query recounts pending writes from the shared database.
  const counters = values as Job['counters'];
  return {
    id: event.id,
    state: 'running',
    counters: saved?.id === event.id ? { ...counters, pending: saved.counters.pending } : counters,
    error: null,
    finished_at: null
  };
}

/** A stop can race the last in-flight lookup. There is then nothing left to resume. */
export function completed(job: Job) {
  return job.state !== 'running' && job.counters.done === job.counters.total;
}

export function progressLabel(job: Job, enabled: boolean) {
  const counts = { done: formatNumber(job.counters.done), total: formatNumber(job.counters.total) };
  if (job.state === 'running') return m.batch_running(counts);
  if (completed(job) && job.finished_at !== null)
    return m.batch_done({ when: formatDayTime(new Date(job.finished_at * 1000)) });
  if (!enabled) return m.batch_turned_off(counts);
  if (job.error === 'LRCLIB unavailable') return m.batch_offline(counts);
  return m.batch_stopped(counts);
}
