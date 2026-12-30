import type { components } from '../../api/schema';
import { formatDayTime } from '../../i18n/format';
import { m } from '../../paraglide/messages';
import type { LibraryRoot } from '../tabs';
import type { Report, RootCheck } from './access.svelte';

export const nameOf = (library: LibraryRoot) =>
  library === 'music' ? m.lib_music() : m.lib_audiobooks();
export const folderOf = (library: LibraryRoot) =>
  library === 'music' ? m.settings_music_dir() : m.settings_audiobooks_dir();

export const labels = {
  checking: m.storage_state_checking,
  testing: m.storage_state_testing,
  readonly: m.storage_state_readonly,
  untested: m.storage_state_untested,
  blocked: m.storage_state_blocked,
  partial: m.storage_state_partial,
  ok: m.storage_state_ok,
  missing: m.storage_state_missing,
  unknown: m.storage_state_unknown,
  unreadable: m.storage_state_unreadable
};

export function statusOf(
  check: Pick<RootCheck, 'testing' | 'reading' | 'report' | 'failed'>
): keyof typeof labels {
  if (check.testing) return 'testing';
  if (check.reading) return 'checking';
  const report = check.report;
  if (!report || check.failed) return 'unknown';
  switch (report.preliminary.access) {
    case 'unreachable':
      return 'missing';
    case 'unreadable':
      return 'unreadable';
    case 'read_only':
      return 'readonly';
    case 'appears_writable':
      if (report.last_probe?.failure?.reason === 'probe_unsupported') return 'unknown';
      if (report.last_probe?.writable === false) return 'blocked';
      if (report.partial) return 'partial';
      return report.last_probe ? 'ok' : 'untested';
    default:
      return 'unknown';
  }
}

const reasons = {
  missing: m.storage_why_missing,
  not_directory: m.storage_why_directory,
  permission_denied: m.storage_why_denied,
  read_only_mount: m.storage_why_readonly,
  out_of_space: m.storage_why_full,
  timed_out: m.storage_why_timeout,
  probe_unsupported: m.storage_why_unsupported,
  io: m.storage_why_io
};
const stages = {
  open_folder: m.storage_stage_open,
  create: m.storage_stage_create,
  write: m.storage_stage_write,
  remove: m.storage_stage_remove
};

export function reasonOf({
  reason,
  stage
}: {
  reason: components['schemas']['MediaReason'];
  stage?: components['schemas']['MediaProbeStage'] | null;
}) {
  return [stage && stages[stage](), reasons[reason]()].filter(Boolean).join(' · ');
}

export function preliminary(check: RootCheck) {
  if (check.reading) return m.storage_pre_running();
  const pre = check.report?.preliminary;
  if (!pre) return m.storage_pre_failed();
  const label = {
    read_only: m.storage_pre_readonly,
    appears_writable: m.storage_pre_ok,
    unreachable: m.storage_state_missing,
    unreadable: m.storage_state_unreadable,
    inconclusive: m.storage_pre_failed,
    unconfigured: m.settings_not_configured
  }[pre.access]();
  return pre.reason ? label + ' · ' + reasons[pre.reason]() : label;
}

export function probeTime(probe: NonNullable<Report['last_probe']>) {
  return formatDayTime(new Date(probe.checked_at * 1000));
}
