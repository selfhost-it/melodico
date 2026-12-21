import type { components } from '../api/schema';

export type Snapshot = components['schemas']['Snapshot'];

export function canRestore(latest?: Snapshot | null): latest is Snapshot {
  return !!latest;
}

export type RestoreJob = { id: number; file: string; bootId: string };
export type RestoreStatus = components['schemas']['RestoreStatus'];
type Server = Pick<components['schemas']['ServerAdminInfo'], 'boot_id' | 'restored_from'>;

/** A finished job only prepares the file. The next process confirms whether it was applied. */
export function restoreOutcome(job: RestoreJob, status?: RestoreStatus | null, server?: Server) {
  // A restored database may contain an unrelated job with the same ID.
  if (server && server.boot_id !== job.bootId) {
    return server.restored_from === job.file ? 'restored' : 'unchanged';
  }
  if (status?.id === job.id && (status.state === 'failed' || status.state === 'cancelled')) {
    return 'failed';
  }
  return 'waiting';
}
