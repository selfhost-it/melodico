import type { JobProgress } from '../api/events.svelte';
import type { components } from '../api/schema';
import { formatDayTime, formatNumber } from '../i18n/format';
import { m } from '../paraglide/messages';

export type ScanState = components['schemas']['ScanState'];
type Refusal = components['schemas']['ScanRefusal'];

export type ScanWarning = {
  library: 'music' | 'audiobooks';
  refusal: Refusal;
  jobId: number;
};

/**
 * The scan in Settings and the admin menu: a scan running, or when the last one ended (null: never) and how:
 * refused by a library guard, cancelled, failed, or done.
 */
export type ScanView =
  | { running: true; percent: number; albumsAdded: number }
  | { running: false; last: Date | null; ended: 'done' | 'refused' | 'failed' | 'cancelled' };

const counter = (counters: unknown, name: string) =>
  Number((counters as Record<string, unknown> | null | undefined)?.[name] ?? 0);
const albumsAdded = (counters: unknown) => counter(counters, 'albums_added');

// A partial scan tells nothing about files outside its scope.
function fullScan(state: ScanState | undefined) {
  return state?.last_full ?? (state?.last?.partial ? undefined : state?.last);
}

export function scanWarnings(state: ScanState | undefined, includePartial = true): ScanWarning[] {
  const full = fullScan(state);
  const runs = includePartial ? [state?.last, ...(state?.partial_refusals ?? []), full] : [full];
  const music = runs.find((run) => run?.music_refusal);
  const books = runs.find((run) => run?.audiobooks_refusal);
  const warnings: ScanWarning[] = [];
  if (music?.music_refusal && (!includePartial || music.id > (state?.music_checked ?? -1))) {
    warnings.push({ library: 'music', refusal: music.music_refusal, jobId: music.id });
  }
  if (
    books?.audiobooks_refusal &&
    (!includePartial || books.id > (state?.audiobooks_checked ?? -1))
  ) {
    warnings.push({ library: 'audiobooks', refusal: books.audiobooks_refusal, jobId: books.id });
  }
  return warnings;
}

export function warningReason({ library, refusal }: ScanWarning): string {
  const reason =
    refusal.reason === 'missing'
      ? m.scan_missing()
      : refusal.reason === 'empty'
        ? m.scan_empty()
        : m.scan_too_many_missing();
  return m.scan_reason({
    library: library === 'music' ? m.lib_music() : m.lib_audiobooks(),
    reason
  });
}

export function warningCounts({ library, refusal }: ScanWarning): string {
  const known = formatNumber(refusal.known);
  if (refusal.reason === 'missing') {
    return library === 'music'
      ? m.scan_unreachable_music({ known })
      : m.scan_unreachable_books({ known });
  }
  const missing = formatNumber(refusal.missing);
  return library === 'music'
    ? m.scan_missing_music({ missing, known })
    : m.scan_missing_books({ missing, known });
}

// Servers predating per-root counts can only report a generic failure.
export function legacyRefusal(state: ScanState | undefined): boolean {
  const full = fullScan(state);
  return !!(
    full &&
    !full.music_refusal &&
    !full.audiobooks_refusal &&
    full.state === 'failed' &&
    full.error?.includes('not mounted')
  );
}

export function refused(state: ScanState | undefined): boolean {
  const full = fullScan(state);
  // A scan saved by an older server has only an error message. Never authorize from that alone.
  return !!(full?.music_refusal || full?.audiobooks_refusal || legacyRefusal(state));
}

/**
 * What both views show: the progress of the events if any (`job.progress`), else the state of
 * `GET /api/library/scan`.
 */
export function scanView(state: ScanState | undefined, progress?: JobProgress): ScanView {
  const running = progress ?? state?.running;
  if (running) {
    return { running: true, percent: running.percent, albumsAdded: albumsAdded(running.counters) };
  }
  const full = fullScan(state);
  const finished = full?.finished_at;
  const ended = refused(state)
    ? 'refused'
    : full?.state === 'failed' || full?.state === 'cancelled'
      ? full.state
      : 'done';
  return { running: false, last: finished ? new Date(finished * 1000) : null, ended };
}

// The event stream is the source of the connection light in the admin menu.
export function serverLine(online: boolean, view: ScanView): string {
  if (!online) return m.server_offline();
  if (view.running) return m.user_status_scan_running({ percent: view.percent });
  if (!view.last) return m.user_status_scan_never();
  if (view.ended === 'refused') return m.user_status_scan_refused();
  const when = formatDayTime(view.last);
  if (view.ended === 'cancelled') return m.user_status_scan_cancelled({ when });
  return view.ended === 'failed'
    ? m.user_status_scan_failed({ when })
    : m.user_status_scan_last({ when });
}

// The previous full result stays visible even while another job runs.
export function lastScan(state: ScanState): string {
  const full = fullScan(state);
  if (!full?.finished_at) return m.scan_never();
  const when = formatDayTime(new Date(full.finished_at * 1000));
  if (refused(state)) return m.scan_refused({ when });
  if (full.state === 'cancelled') return m.scan_cancelled({ when });
  return full.state === 'failed' ? m.scan_failed({ when }) : m.scan_last({ when });
}

/** The scan of the last step of the setup: its files, how it ended, or none yet. */
export type SetupScan =
  | { state: 'running'; percent: number; filesDone: number; files: number }
  | { state: 'done'; albumsAdded: number }
  | { state: 'failed' }
  | { state: 'waiting' };

/** The same sources as `scanView`: the events over `GET /api/library/scan`. */
export function setupScan(state: ScanState | undefined, progress?: JobProgress): SetupScan {
  const running = progress ?? state?.running;
  if (running) {
    const { percent, counters } = running;
    const files = counter(counters, 'files');
    return { state: 'running', percent, filesDone: counter(counters, 'files_done'), files };
  }
  const last = state?.last;
  if (!last) return { state: 'waiting' };
  if (last.state === 'failed') return { state: 'failed' };
  return { state: 'done', albumsAdded: albumsAdded(last.counters) };
}
