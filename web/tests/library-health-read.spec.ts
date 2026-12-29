import { checkA11y, expect, signIn, test } from './fixtures';

const checked = 1_771_523_650;
const scope = {
  checked_at: checked,
  folders: ['A'],
  folder_count: 1,
  found: 1005,
  truncated: true
};
const issue = {
  id: 1,
  path: 'A/Primo.flac',
  phase: 'tags',
  category: 'format',
  observed_at: checked
};
const items = [
  issue,
  { ...issue, id: 2, path: 'B', category: 'permission', phase: 'walk' },
  { ...issue, id: 3, path: null, category: 'unknown', phase: 'walk' },
  { ...issue, id: 4, path: 'A', category: 'name', phase: 'walk' }
];

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    const it = locale === 'it-IT';
    test.use({ locale, expectedErrors: [/status of 503/], viewport: { width: 370, height: 840 } });
    test('read issues have separate scope, cancellation and safe folder links', async ({
      page
    }) => {
      await signIn(page);
      const posts: string[] = [];
      page.on('request', (r) => {
        if (r.method() === 'POST' && r.url().includes('/scan')) posts.push(r.url());
      });
      await page.route('**/api/library/scan', (r) =>
        r.fulfill({
          json: { last: { id: 5, partial: true, state: 'cancelled', finished_at: checked + 40 } }
        })
      );
      await page.route('**/api/admin/library/health', (r) =>
        r.fulfill({ json: { missing: 0, unreadable: 4 } })
      );
      let offline = true;
      await page.route('**/api/admin/library/health/unreadable**', (r) =>
        offline
          ? r.fulfill({ status: 503, json: { error: { code: 'unavailable' } } })
          : r.fulfill({ json: { items, total: 4, next: null, latest: scope, max_details: 1000 } })
      );
      await page.goto('/settings/library');
      const health = page.getByRole('region', {
        name: it ? 'Salute della libreria' : 'Library health'
      });
      await health.getByRole('link', { name: it ? 'Problemi di lettura' : 'Read issues' }).click();
      const retry = health.getByRole('button', { name: it ? 'Riprova' : 'Try again' });
      await expect(retry).toBeVisible();
      offline = false;
      await retry.click();
      await expect(health).toContainText('A/Primo.flac');
      await expect(health).toContainText(
        it ? 'parziale è stata annullata' : 'partial scan was canceled'
      );
      await expect(health).toContainText(it ? 'limite' : 'stores up to');
      await expect(health).toContainText(it ? 'altre cartelle' : 'Other folders');
      await expect(health).toContainText(it ? 'Causa sconosciuta' : 'Unknown cause');
      await expect(health).toContainText(it ? 'Accesso negato' : 'Permission denied');
      await expect(health.getByRole('link')).toHaveCount(1);
      await expect(health.getByRole('link')).toHaveAttribute('href', '/settings/library/music/A');
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(
        true
      );
      await checkA11y(page);
      expect(posts).toEqual([]);
    });
  });
}
