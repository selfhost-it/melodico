import type { components } from '../api/schema';
import { m } from '../paraglide/messages';

type Folder = components['schemas']['ServerFolder'];

const states: Record<Folder['state'], () => string> = {
  readable: m.folder_readable,
  empty: m.folder_empty,
  not_found: m.folder_not_found,
  unreadable: m.folder_unreadable
};

const watcherStates: Record<components['schemas']['WatcherState'], () => string> = {
  starting: m.watcher_starting,
  running: m.watcher_running,
  waiting: m.watcher_waiting,
  off: m.watcher_off,
  failed: m.watcher_failed
};

/** What the file watcher does now, as a line of the page; none without a music folder. */
export const watcherFacts = (state: components['schemas']['WatcherState'] | null | undefined) =>
  state ? [{ label: m.settings_watcher_state(), value: watcherStates[state]() }] : [];

/** A folder of melodico.toml as a line of the page: its path and its state, or "not configured". */
export function folderFact(label: string, folder: Folder | null | undefined) {
  if (!folder) return { label, value: m.settings_not_configured() };
  return { label, value: folder.path, note: states[folder.state]() };
}
