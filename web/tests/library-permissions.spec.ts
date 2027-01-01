import { checkA11y, expect, signIn, test } from './fixtures';
import { issue, list } from './issues';
import type { Report } from '../src/lib/settings/storage/access.svelte';

const access = '**/api/admin/library/access';
const url = '/settings/configuration';

function music(count: number, checked: number): Report {
  return {
    preliminary: { root: 'music', access: 'appears_writable', reason: null, checked_at: checked },
    last_probe: { checked_at: checked, writable: true, failure: null, folders_checked: 2 },
    partial: count > 0,
    affected_works: count,
    problems: ['One/Broken', 'Two/Repaired'].slice(0, count).map((folder, work_id) => ({
      work_id: work_id + 1,
      folder,
      reason: 'permission_denied',
      stage: 'create'
    }))
  };
}
const books: Report = {
  ...music(0, 100),
  preliminary: { root: 'audiobooks', access: 'appears_writable', reason: null, checked_at: 101 }
};

for (const it of [false, true])
  test.describe(it ? 'Italian phone' : 'English desktop', () => {
    test.use({
      locale: it ? 'it-IT' : 'en-US',
      viewport: it ? { width: 390, height: 844 } : { width: 1440, height: 960 }
    });
    test('one repaired album leaves one issue and preserves the other library', async ({
      page
    }) => {
      await signIn(page);
      await list(page, [
        { ...issue(1, 'access', 'Broken'), folder: 'One/Broken', reason: 'permission_denied' }
      ]);
      const pending = Promise.withResolvers<void>();
      let checks = 0;
      await page.route(access, (route) => route.fulfill({ json: [music(2, 200), books] }));
      await page.route(access + '/music', async (route) => {
        checks++;
        expect(route.request().postDataJSON()).toEqual({ action: 'recheck' });
        await pending.promise;
        await route.fulfill({ json: music(1, 300) });
      });
      await page.goto(url);
      const root = page.getByRole('region', { name: it ? 'Musica' : 'Music', exact: true });
      const booksPanel = page.getByRole('region', {
        name: it ? 'Audiolibri' : 'Audiobooks',
        exact: true
      });
      const partial = root.getByText(
        it ? 'Accesso in scrittura parziale' : 'Partial write access',
        { exact: true }
      );
      const details = root.getByRole('link', {
        name: it ? 'Mostra dettagli · Musica' : 'Show details · Music'
      });
      await expect(partial).toBeVisible();
      await expect(root.getByText(/2 album/)).toBeVisible();
      await expect(root.locator('time')).toHaveAttribute(
        'datetime',
        new Date(200000).toISOString()
      );
      await expect(booksPanel.locator('time')).toHaveAttribute(
        'datetime',
        new Date(100000).toISOString()
      );
      await checkA11y(page);
      const combobox = booksPanel.getByRole('combobox').first();
      await page.route(access + '/audiobooks', async (route) => {
        expect(route.request().postDataJSON()).toEqual({ action: 'select' });
        await route.fulfill({
          json: { ...books, last_probe: { ...books.last_probe, checked_at: 125 } }
        });
      });
      await combobox.press('Enter');
      await page.getByRole('option').last().click();
      await expect(page.getByRole('option')).toHaveCount(0);
      await expect(booksPanel.locator('time')).toHaveAttribute(
        'datetime',
        new Date(125000).toISOString()
      );
      await root
        .getByRole('button', { name: it ? 'Ricontrolla · Musica' : 'Check again · Music' })
        .press('Enter');
      const busy = root.getByRole('button', {
        name: it ? 'Prova in corso… · Musica' : 'Testing… · Music'
      });
      await expect(busy).toBeFocused();
      await expect(busy).toBeDisabled();
      await page.keyboard.press('Enter');
      pending.resolve();
      await expect(partial).toBeVisible();
      await expect(root.getByText(/1 album/)).toBeVisible();
      await expect(root.locator('time')).toHaveAttribute(
        'datetime',
        new Date(300000).toISOString()
      );
      await expect(booksPanel.locator('time')).toHaveAttribute(
        'datetime',
        new Date(125000).toISOString()
      );
      expect(checks).toBe(1);
      await details.press('Enter');
      await expect(page).toHaveURL('/settings/library#sync-problems');
      const issues = page.locator('#sync-problems');
      await expect(issues).toBeFocused();
      await expect(issues.getByRole('listitem')).toHaveCount(1);
      await expect(issues).toContainText('One/Broken');
      await expect(issues).not.toContainText('Two/Repaired');
      await checkA11y(page);
      await page.getByRole('tab', { name: it ? 'Configurazione' : 'Configuration' }).click();
      await expect(combobox).toHaveAccessibleName(
        it ? /Cartella degli audiolibri/ : /Audiobooks folder/
      );
    });
  });

test('missing configuration hides the music controls, unlike an unreachable root', async ({
  page
}) => {
  await signIn(page);
  const report: Report = {
    ...music(0, 100),
    last_probe: null,
    preliminary: { root: 'music', access: 'unconfigured', reason: null, checked_at: 100 }
  };
  await page.route(access, (route) => route.fulfill({ json: [report, books] }));
  await page.goto(url);
  const panel = page.locator('#storage');
  await expect(panel.getByRole('combobox')).toHaveCount(2);
  await expect(panel.getByRole('region', { name: 'Music', exact: true })).toHaveCount(0);
  report.preliminary.access = 'unreachable';
  report.preliminary.reason = 'missing';
  await page.reload();
  await expect(panel.getByRole('combobox')).toHaveCount(7);
  const root = panel.getByRole('region', { name: 'Music', exact: true });
  await expect(root.getByRole('combobox', { name: /Artist profiles/ })).toBeVisible();
  await expect(root.getByRole('combobox', { name: /Artist photos/ })).toBeVisible();
  await expect(root.getByText('Unavailable', { exact: true })).toBeVisible();
  await expect(root.getByRole('button', { name: /How to grant access/ })).toBeVisible();
  await checkA11y(page);
});

test.describe('a failed access request', () => {
  test.use({ expectedErrors: [/status of 502/], viewport: { width: 320, height: 760 } });
  test('shows the previous test time until a new report arrives', async ({ page }) => {
    await signIn(page);
    await page.route(access, (route) => route.fulfill({ json: [music(0, 200), books] }));
    let failed = false;
    await page.route(access + '/music', async (route) => {
      if (failed) return route.fulfill({ json: music(0, 300) });
      failed = true;
      return route.fulfill({
        status: 502,
        json: { error: { code: 'gateway', message: 'failed' } }
      });
    });
    await page.goto(url);
    const root = page.getByRole('region', { name: 'Music', exact: true });
    const check = root.getByRole('button', { name: 'Check again · Music' });
    await check.press('Enter');
    await expect(root.getByRole('alert')).toHaveText(/The check failed/);
    await expect(root.locator('time')).toHaveAttribute('datetime', new Date(200000).toISOString());
    await expect(root.getByText('Status unavailable', { exact: true })).toBeVisible();
    expect(
      await page.locator('#storage').evaluate((node) => node.scrollWidth <= node.clientWidth)
    ).toBe(true);
    await checkA11y(page);
    await check.press('Enter');
    await expect(root.getByText('Writable', { exact: true })).toBeVisible();
    await expect(root.locator('time')).toHaveAttribute('datetime', new Date(300000).toISOString());
    await expect(root.getByRole('alert')).toHaveCount(0);
  });
});

test.describe('narrow Italian navigation', () => {
  test.use({ locale: 'it-IT' });
  test('the settings tabs scroll on one line and both library labels fit the drawer', async ({
    page
  }) => {
    await signIn(page);
    await page.route(access, (route) => route.fulfill({ json: [music(2, 200), books] }));
    await page.goto(url);
    const tabs = page.getByRole('tablist', { name: 'Sezioni delle impostazioni' });
    await expect(tabs.getByRole('tab')).toHaveCount(5);
    await page.evaluate(() => document.fonts.ready);
    for (const width of [1099, 768, 390, 320]) {
      await page.setViewportSize({ width, height: 820 });
      await expect
        .poll(() =>
          tabs.evaluate((list) => {
            const markers = Array.from(list.querySelectorAll<HTMLElement>('[role=tab]'));
            const selected = list.querySelector<HTMLElement>('[aria-selected=true]')!;
            const box = list.getBoundingClientRect();
            const active = selected.getBoundingClientRect();
            return (
              new Set(markers.map((item) => item.offsetTop)).size === 1 &&
              markers.every((item) => item.scrollWidth <= item.clientWidth + 1) &&
              getComputedStyle(list).overflowX === 'auto' &&
              active.left >= box.left - 1 &&
              active.right <= box.right + 1 &&
              document.documentElement.scrollWidth <= window.innerWidth
            );
          })
        )
        .toBe(true);
    }
    await page.getByRole('button', { name: 'Come dare l’accesso · Musica' }).press('Enter');
    const drawer = page.getByRole('dialog');
    const roots = drawer.getByRole('tablist', { name: 'Libreria', exact: true });
    await expect(roots.getByRole('tab')).toHaveText(['Musica', 'Audiolibri']);
    for (const width of [320, 390, 768, 1099]) {
      await page.setViewportSize({ width, height: 820 });
      await expect
        .poll(() =>
          roots.evaluate((list) => {
            const box = list.getBoundingClientRect();
            const labels = Array.from(list.querySelectorAll<HTMLElement>('[role=tab]'));
            return labels.every(
              (item) =>
                item.scrollWidth <= item.clientWidth + 1 &&
                item.getBoundingClientRect().left >= box.left - 1 &&
                item.getBoundingClientRect().right <= box.right + 1
            );
          })
        )
        .toBe(true);
      expect(await drawer.evaluate((item) => item.scrollWidth <= item.clientWidth + 1)).toBe(true);
    }
    await drawer.getByRole('tab', { name: 'Audiolibri' }).click();
    await expect(drawer).toHaveAccessibleName(/Scrittura nella cartella degli audiolibri/);
    await drawer.getByRole('tab', { name: 'Linux (systemd)' }).click();
    await expect(drawer.getByRole('textbox').first()).toHaveValue(
      '[Service]\nReadWritePaths=-/srv/audiobooks'
    );
    await expect(drawer.getByText(/mancava all’avvio/)).toBeVisible();
  });
});
