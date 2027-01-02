import { createQuery } from '@tanstack/svelte-query';
import { api, body, keys, queryClient } from '../../api';
import type { components } from '../../api/schema';
import { formatNumber } from '../../i18n/format';
import { m } from '../../paraglide/messages';
import type { Me } from '../../shell/session';

export type SyncIssue = components['schemas']['SyncIssue'];
export type IssueState = components['schemas']['IssueState'];
export const pageSize = 20;
const url = '/api/admin/library/issues';

export const countLabel = (count: number) =>
  count === 1 ? m.sync_menu_one() : m.sync_menu_other({ count: formatNumber(count) });

// Never reuse a previous user's counts or list when permissions change.
export const issueScope = (me: Me | undefined) =>
  me?.role === 'admin' ? [me.id, ...me.libraries].join('/') : undefined;
export const issueCounts = (me: () => Me | undefined) =>
  createQuery(() => ({
    queryKey: [...keys.issues, 'counts', issueScope(me())],
    queryFn: async ({ signal }) =>
      body(await api.GET(url, { params: { query: { limit: 0 } }, signal })),
    enabled: !!issueScope(me()),
    gcTime: 0
  }));

export async function pageOfIssues(
  state: IssueState,
  cursor: string | undefined,
  signal: AbortSignal
) {
  const offset = Number(cursor ?? 0);
  const result = body(
    await api.GET(url, { params: { query: { state, limit: pageSize, offset } }, signal })
  );
  const total = result[state];
  return {
    items: result.items,
    total,
    next: offset + pageSize < total ? String(offset + pageSize) : null
  };
}

export async function albumDecisions(album: number, signal: AbortSignal) {
  const result = body(await api.GET(url, { params: { query: { album_id: album } }, signal }));
  return {
    items: result.items.filter(
      (item) =>
        item.library === 'music' &&
        item.work_id === album &&
        !item.resolved_at &&
        item.category === 'metadata'
    ),
    total: result.open + result.ignored
  };
}

export const updateIssue = (id: number, action: 'ignore' | 'edition' | 'refresh') =>
  api.POST('/api/admin/library/issues/{id}', { params: { path: { id } }, body: { action } });
export const refreshIssues = () => queryClient.invalidateQueries({ queryKey: keys.issues });
