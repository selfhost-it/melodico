import { api, ApiError, keys, live, queryClient } from '../api';
import type { JobEnd, JobProgress } from '../api/events.svelte';
import type { components } from '../api/schema';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';

/** The job that updates the radio catalog from radio-browser (docs/radio.md). */
export const CATALOG_JOB = 'radio_catalog';

/** The update running as the server tells it: under `keys.jobs`, so `job.finished` refreshes it. */
export const catalogKey = [...keys.jobs, CATALOG_JOB];

/** A job running, as `GET /api/admin/radio/catalog` tells it. */
export type RunningJob = components['schemas']['RunningJob'];

/** "Aggiorna ora" of the Radio page: an update running, the last one failed, or neither. */
export type CatalogUpdate =
  { state: 'running'; percent: number; stations: number } | { state: 'failed' } | { state: 'idle' };

/**
 * What the button shows: the progress of the job from its events, else the update the server says
 * runs (a page opened during an update has seen no `job.progress` of it yet) unless its end came
 * since, else how the last one ended.
 */
export function catalogUpdate(
  progress?: JobProgress,
  ended?: JobEnd,
  running?: RunningJob | null
): CatalogUpdate {
  const current = progress ?? (running && running.id > (ended?.id ?? 0) ? running : undefined);
  if (current) {
    return {
      state: 'running',
      percent: current.percent,
      stations: current.counters?.stations ?? 0
    };
  }
  return ended?.state === 'failed' ? { state: 'failed' } : { state: 'idle' };
}

/** The update running now, for `catalogKey`. */
export async function runningUpdate(): Promise<RunningJob | null> {
  const { data } = await api.GET('/api/admin/radio/catalog');
  return data!.running ?? null;
}

/**
 * Starts an update of the catalog. Until its first `job.progress` it shows as running at 0%, unless
 * its `job.finished` came first: radio-browser out of reach fails it at once. An update already
 * running, such as the weekly one, starts no other and says so; the page then asks the server for it.
 */
export async function updateCatalog(): Promise<void> {
  delete live.ended[CATALOG_JOB];
  try {
    const { data } = await api.POST('/api/admin/radio/catalog');
    const id = data!.job_id;
    if (live.ended[CATALOG_JOB]?.id !== id) {
      live.jobs[CATALOG_JOB] ??= { id, kind: CATALOG_JOB, percent: 0 };
    }
  } catch (error) {
    if (error instanceof ApiError && error.code === 'job_running') {
      toast(m.settings_job_running());
      void queryClient.invalidateQueries({ queryKey: catalogKey });
    }
    // A 403 has its toast already (api/errors.ts).
    else if (!(error instanceof ApiError && error.status === 403)) toast(m.settings_job_failed());
  }
}
