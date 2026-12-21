import { getAbortSignal } from 'svelte';
import { api, ApiError, connection, live, queryClient } from '../api';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { restoreOutcome, type RestoreJob, type RestoreStatus } from './restore';

const key = 'melodico.restore';

function loadJob(): RestoreJob | undefined {
  try {
    const saved: Partial<RestoreJob> | null = JSON.parse(sessionStorage.getItem(key) ?? 'null');
    if (
      saved &&
      typeof saved.id === 'number' &&
      Number.isSafeInteger(saved.id) &&
      saved.id > 0 &&
      typeof saved.file === 'string' &&
      /^melodico-\d{8}-\d{4}\.db$/.test(saved.file) &&
      typeof saved.bootId === 'string' &&
      saved.bootId
    ) {
      return { id: saved.id, file: saved.file, bootId: saved.bootId };
    }
  } catch {
    // Unavailable storage or an invalid entry leaves nothing to resume.
  }
}

// Survive a Settings tab switch even while the POST is still in flight.
export const pending = $state<{ starting?: symbol; job?: RestoreJob }>({ job: loadJob() });
// A check in the shell can finish before the card mounts, even on a Library reload.
let settled: boolean | undefined;

export function setRestoreJob(job: RestoreJob | undefined) {
  settled = undefined;
  pending.job = job;
  pending.starting = undefined;
  try {
    if (job) sessionStorage.setItem(key, JSON.stringify(job));
    else sessionStorage.removeItem(key);
  } catch {
    // With storage disabled the job still survives navigation within the app.
  }
}

function failure(status?: RestoreStatus | null) {
  const message = status?.state === 'cancelled' ? m.restore_cancelled() : m.restore_failed();
  return status?.error ? `${message} ${status.error}` : message;
}

// Mounting a card must not abort a check already in flight in the shell.
let card: ((restored: boolean) => void) | undefined;
let recheck: (() => void) | undefined;

export function onRestoreEnd(callback: (restored: boolean) => void) {
  card = callback;
  if (settled !== undefined) {
    // Let navigation finish moving focus before the card gives it back to Restore.
    requestAnimationFrame(() => {
      if (card !== callback || settled === undefined) return;
      const restored = settled;
      settled = undefined;
      callback(restored);
    });
  } else recheck?.();
  return () => {
    if (card === callback) card = undefined;
  };
}

/** Run in the signed-in shell so leaving Settings cannot hide a restart. */
export function watchRestore() {
  const request = pending.job;
  if (!request) return;
  const finish = (restored: boolean) => {
    setRestoreJob(undefined);
    if (card) card(restored);
    else settled = restored;
  };
  const ended = live.ended.restore;
  if (restoreOutcome(request, ended) === 'failed') {
    toast(failure(ended));
    finish(false);
    return;
  }
  if (!connection.online) return;
  const signal = getAbortSignal();
  let retry: ReturnType<typeof setTimeout>;
  const verify = async () => {
    recheck = undefined;
    try {
      const { data } = await api.GET('/api/server/info', {
        params: { query: { restore_job_id: request.id } },
        cache: 'no-store',
        signal
      });
      if (signal.aborted || !data?.admin) return;
      const status = data.admin.restore_job;
      const outcome = restoreOutcome(request, status, data.admin);
      if (outcome === 'waiting') {
        recheck = verify;
        return;
      }
      if (outcome === 'restored') {
        // Drop stale forms and lists before they can reopen. Only reload visible data.
        queryClient.removeQueries({ type: 'inactive' });
        await queryClient.invalidateQueries();
        if (signal.aborted) return;
        toast(m.restore_success());
      } else {
        toast(outcome === 'failed' ? failure(status) : m.restore_unchanged());
      }
      finish(outcome === 'restored');
    } catch (error) {
      // A failed read during restart says nothing about the outcome.
      if (signal.aborted || (error instanceof ApiError && [401, 403].includes(error.status)))
        return;
      retry = setTimeout(verify, 3000);
    }
  };
  void verify();
  return () => {
    recheck = undefined;
    clearTimeout(retry);
  };
}
