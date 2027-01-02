import type { Route } from '@playwright/test';
import {
  albumMenu,
  compare,
  fakeDeezer,
  fakeMatch,
  fakePreview,
  found,
  pickEntry
} from './deezer-fake';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';
import { issue } from './issues';

const blocked = (route: Route, kind: string) =>
  route.fulfill({
    status: 409,
    json: { error: { code: 'metadata_conflict', message: 'Decision needed', details: { kind } } }
  });

test.use({ expectedErrors: [/status of 40[49]/] });

test('an existing metadata conflict leads straight to Settings instead of an offline error', async ({
  page
}) => {
  await signIn(page);
  const album = await albumId(page, 'Due rive');
  await fakeDeezer(page, found);
  await page.route('**/api/albums/*/deezer/search', (route) => blocked(route, 'ambiguous'));
  await page.goto('/albums/' + album);
  await page.getByRole('button', { name: 'More actions for Due rive' }).click();
  await pickEntry(page, 'Search metadata');
  const dialog = page.getByRole('dialog', { name: 'Metadata from Deezer' });
  await expect(dialog.getByRole('alert')).toContainText(
    'The recording could not be identified reliably'
  );
  await expect(dialog.getByRole('alert')).toContainText('Resolve the sync problem in Settings');
  await expect(dialog.getByRole('button', { name: 'Review sync problem' })).toBeFocused();
  await expect(dialog.getByRole('searchbox')).toHaveCount(0);
  await checkA11y(page);
});

test.describe('returning from settings', () => {
  test.use({ locale: 'it-IT' });
  test('an ignored edition conflict opens directly and returning fetches new matches without replaying the save', async ({
    page
  }) => {
    const searches = await fakeDeezer(page, found);
    const previews = await fakePreview(page);
    const matches = await fakeMatch(page, { same: true });
    const panel = await compare(page);
    const album = Number(new URL(page.url()).pathname.split('/').at(-1));
    let saves = 0;
    let resolved = false;
    await page.route('**/api/albums/*/deezer/import', (route) => {
      saves++;
      return blocked(route, 'edition');
    });
    const row = {
      ...issue(42, 'edition', 'Due rive'),
      work_id: album,
      creator: 'Lago Nero',
      detected_at: Math.floor(Date.now() / 1000) - 3600,
      ignored_at: Math.floor(Date.now() / 1000) - 1800,
      before: { tracks: 4, discs: 1, duration_ms: 900000 },
      after: { tracks: 4, discs: 1, duration_ms: 900000 }
    };
    await page.route('**/api/admin/library/issues?*', (route) => {
      const focused = new URL(route.request().url()).searchParams.get('album_id') === String(album);
      return route.fulfill({
        json: {
          open: focused ? 0 : 30,
          ignored: resolved ? 0 : 1,
          resolved: resolved ? 1 : 0,
          items: focused && !resolved ? [row] : []
        }
      });
    });
    await page.route('**/api/admin/library/issues/42', (route) => {
      expect(route.request().postDataJSON()).toEqual({ action: 'edition' });
      resolved = true;
      return route.fulfill({ status: 204 });
    });
    await panel.getByRole('button', { name: /Importa metadati/ }).click();
    await expect(panel.getByRole('alert')).toContainText('Possibile cambio di edizione');
    const review = panel.getByRole('button', { name: 'Verifica il problema' });
    await expect(review).toBeFocused();
    await checkA11y(page);
    await review.press('Enter');
    const section = page.locator('#sync-problems');
    await expect(section.getByRole('listitem')).toHaveCount(1);
    await expect(section.getByRole('button', { name: /Ignora/ })).toHaveCount(0);
    await checkA11y(page);
    await section.getByRole('button', { name: /Verifica l’edizione/ }).click();
    await page.getByRole('button', { name: 'Riusa i dati salvati' }).click();
    const back = section.getByRole('button', { name: 'Torna al confronto' });
    await expect(back).toBeVisible();
    expect(searches).toEqual(['']);
    await back.press('Enter');
    await expect(panel.getByRole('button', { name: /Importa metadati/ })).toBeEnabled();
    expect(searches).toEqual(['', '1']);
    expect(previews).toHaveLength(2);
    expect(matches).toHaveLength(2);
    expect(saves).toBe(1);
  });

  test('a replaced track requires a fresh comparison and a new confirmation', async ({ page }) => {
    await fakeDeezer(page, found);
    const previews = await fakePreview(page);
    const matches = await fakeMatch(page, { same: true });
    const revisions: string[] = [];
    await page.route('**/api/albums/*/deezer/import', (route) => {
      revisions.push(route.request().postDataJSON().revision);
      return route.fulfill({
        status: 409,
        json: { error: { code: 'comparison_changed', message: 'Changed' } }
      });
    });
    const panel = await compare(page);
    const save = panel.getByRole('button', { name: /Importa metadati/ });
    await save.click();
    await expect(panel.getByRole('alert')).toContainText('L’album è cambiato');
    await expect(save).toHaveCount(0);
    await checkA11y(page);
    await panel.getByRole('button', { name: 'Ricarica confronto' }).click();
    await expect(save).toBeEnabled();
    expect(previews).toHaveLength(2);
    expect(matches).toHaveLength(2);
    expect(revisions).toEqual(['v1']);
  });

  test('a fast match cannot skip a delayed conflict during preview', async ({ page }) => {
    await fakeDeezer(page, found);
    const matches = await fakeMatch(page);
    let release!: () => void;
    const wait = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route('**/api/albums/*/deezer/preview', async (route) => {
      await wait;
      return blocked(route, 'changed');
    });
    const panel = await compare(page);
    const next = panel.getByRole('button', { name: 'Continua: abbina i brani' });
    await expect.poll(() => matches.length).toBe(1);
    await expect(next).toBeDisabled();
    release();
    await expect(panel.getByRole('alert')).toContainText(
      'Il file e il database hanno valori diversi'
    );
    await expect(next).toHaveCount(0);
    expect(matches).toHaveLength(1);
  });

  test('a conflict while switching import mode replaces the comparison', async ({ page }) => {
    await fakeDeezer(page, found);
    await fakePreview(page);
    await fakeMatch(page, { same: true });
    const panel = await compare(page);
    const save = panel.getByRole('button', { name: /Importa metadati/ });
    await expect(save).toBeEnabled();
    await page.route('**/api/albums/*/deezer/preview', (route) => blocked(route, 'changed'));
    await panel.getByRole('button', { name: 'Completa solo i campi vuoti' }).click();
    await expect(panel.getByRole('alert')).toContainText(
      'Il file e il database hanno valori diversi'
    );
    await expect(save).toHaveCount(0);
    await checkA11y(page);
  });

  test('restore checks the same album decision and leaves the original import in place', async ({
    page
  }) => {
    await signIn(page);
    const id = await albumId(page, 'Due rive');
    await page.route('**/api/albums/' + id, async (route) => {
      const response = await route.fetch();
      await route.fulfill({ response, json: { ...(await response.json()), deezer_id: 1 } });
    });
    await page.route('**/api/admin/library/issues?album_id=' + id, (route) =>
      route.fulfill({
        json: { open: 1, ignored: 0, resolved: 0, items: [issue(id, 'missing', 'Due rive')] }
      })
    );
    const writes: string[] = [];
    page.on('request', (req) => {
      if (req.url().endsWith('/deezer/restore')) writes.push(req.method());
    });
    await page.goto('/albums/' + id);
    await albumMenu(page);
    await pickEntry(page, 'Annulla importazione Deezer');
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByRole('alert')).toContainText('melodico.json è stato rimosso');
    await expect(dialog.getByRole('button', { name: 'Verifica il problema' })).toBeVisible();
    await checkA11y(page);
    expect(writes).toEqual([]);

    // A different conflict may arise after a clear preflight and before the transaction.
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await page.route('**/api/admin/library/issues?album_id=' + id, (route) =>
      route.fulfill({ json: { open: 0, ignored: 0, resolved: 0, items: [] } })
    );
    await page.route('**/api/albums/*/deezer/restore', (route) => blocked(route, 'conflict'));
    await albumMenu(page);
    await pickEntry(page, 'Annulla importazione Deezer');
    await dialog.getByRole('button', { name: 'Annulla importazione', exact: true }).click();
    await expect(dialog.getByRole('alert')).toContainText(
      'Il file e il database hanno valori diversi'
    );
    await expect(dialog.getByRole('button', { name: 'Verifica il problema' })).toBeFocused();
    expect(writes).toEqual(['POST']);
  });
});
