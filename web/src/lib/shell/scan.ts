import type { JobProgress } from '../api/events.svelte';
import type { components } from '../api/schema';
import { formatDayTime } from '../i18n/format';
import { m } from '../paraglide/messages';

export type ScanState = components['schemas']['ScanState'];

/**
 * The scan in Settings and the admin menu: a scan running, or when the last one ended (null: never) and how:
 * refused on a music folder that looks unmounted, failed, or else done.
 */
export type ScanView =
  | { running: true; percent: number; albumsAdded: number }
  | { running: false; last: Date | null; ended: 'done' | 'refused' | 'failed' };

const counter = (counters: unknown, name: string) =>
  Number((counters as Record<string, unknown> | null | undefined)?.[name] ?? 0);
const albumsAdded = (counters: unknown) => counter(counters, 'albums_added');

/**
 * True if the last scan stopped on a music folder that looks unmounted. The server keeps no
 * code for it, only the text of `ScanError::Refused` (crates/melodico-scanner/src/scan.rs).
 */
export function refused(state: ScanState | undefined): boolean {
  const last = state?.last;
  return last?.state === 'failed' && !!last.error?.includes('not mounted');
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
  const finished = state?.last?.finished_at;
  const ended = refused(state) ? 'refused' : state?.last?.state === 'failed' ? 'failed' : 'done';
  return { running: false, last: finished ? new Date(finished * 1000) : null, ended };
}

// The event stream is the source of the connection light in the admin menu.
export function serverLine(online: boolean, view: ScanView): string {
  if (!online) return m.server_offline();
  if (view.running) return m.user_status_scan_running({ percent: view.percent });
  if (!view.last) return m.user_status_scan_never();
  if (view.ended === 'refused') return m.user_status_scan_refused();
  const when = formatDayTime(view.last);
  return view.ended === 'failed'
    ? m.user_status_scan_failed({ when })
    : m.user_status_scan_last({ when });
}

/** The line of a scan that is not running: when and how the last one ended, or that there was none. */
export function lastScan(view: Extract<ScanView, { running: false }>): string {
  if (!view.last) return m.scan_never();
  const when = formatDayTime(view.last);
  if (view.ended === 'refused') return m.scan_refused({ when });
  return view.ended === 'failed' ? m.scan_failed({ when }) : m.scan_last({ when });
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
