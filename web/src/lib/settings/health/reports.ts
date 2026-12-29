import { api, body } from '../../api';
import { settingsHref } from '../tabs';

export const reports = ['missing', 'unreadable', 'copies', 'incomplete'] as const;
export type Report = (typeof reports)[number];

export function reportHref(report: Report) {
  return `${settingsHref('library', 'health')}?report=${report}`;
}

export const pageSize = 100;
export type ReportData = { items: unknown[]; total: number; next?: string | null };

export async function missingTracks(cursor: string | undefined, signal: AbortSignal) {
  return body(
    await api.GET('/api/admin/library/health/missing', {
      params: { query: { cursor, limit: pageSize } },
      signal
    })
  );
}

export async function unreadablePage(cursor: string | undefined, signal: AbortSignal) {
  return body(
    await api.GET('/api/admin/library/health/unreadable', {
      params: { query: { cursor, limit: pageSize } },
      signal
    })
  );
}

export async function copiesPage(cursor: string | undefined, signal: AbortSignal) {
  return body(
    await api.GET('/api/admin/library/health/copies', {
      params: { query: { cursor, limit: pageSize } },
      signal
    })
  );
}

export const filePageSize = 50;
export async function copyFiles(id: number, cursor: string | undefined, signal: AbortSignal) {
  return body(
    await api.GET('/api/admin/library/health/copies/{id}', {
      params: { path: { id }, query: { cursor, limit: filePageSize } },
      signal
    })
  );
}

export async function incompletePage(cursor: string | undefined, signal: AbortSignal) {
  return body(
    await api.GET('/api/admin/library/health/incomplete', {
      params: { query: { cursor, limit: pageSize } },
      signal
    })
  );
}
