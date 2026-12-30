import type { Page } from '@playwright/test';
import type { IssueState, SyncIssue } from '../src/lib/settings/storage/issues';

export function issue(id: number, kind: string, title: string): SyncIssue {
  return {
    id,
    kind,
    title,
    library: 'music',
    work_id: id,
    creator: 'Group',
    folder: title,
    category: 'metadata',
    detail: null,
    reason: null,
    pending: 1,
    detected_at: 100,
    ignored_at: null,
    resolved_at: null,
    before: null,
    after: null
  };
}

export async function list(page: Page, items: SyncIssue[]) {
  const count = (state: IssueState) =>
    items.filter(
      (item) => (item.resolved_at ? 'resolved' : item.ignored_at ? 'ignored' : 'open') === state
    );
  const writes: { id: number; action: string }[] = [];
  const base = '**/api/admin/library/issues';
  await page.route(base + '?*', async (route) => {
    const params = new URL(route.request().url()).searchParams;
    const offset = Number(params.get('offset'));
    const limit = Number(params.get('limit'));
    const rows = count((params.get('state') ?? 'open') as IssueState);
    await route.fulfill({
      json: {
        open: count('open').length,
        ignored: count('ignored').length,
        resolved: count('resolved').length,
        items: rows.slice(offset, offset + limit)
      }
    });
  });
  await page.route(base + '/*', async (route) => {
    const id = Number(route.request().url().split('/').at(-1));
    const action = route.request().postDataJSON().action;
    const row = items.find((item) => item.id === id)!;
    writes.push({ id, action });
    if (action === 'ignore') row.ignored_at = 200;
    else row.resolved_at = 250;
    await route.fulfill({ status: 204 });
  });
  return writes;
}
