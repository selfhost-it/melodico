import { checkA11y, expect, test, withinToastLife } from './fixtures';
import { bookPage, button, viaMenu } from './openlibrary-fake';

test.use({ locale: 'it-IT' });

for (const covered of [false, true]) {
  test(
    'keeps the imported cover choice when changing editions, file cover ' + covered,
    async ({ page }) => {
      const { imports } = await bookPage(page, true, 'admin', covered);
      const panel = await viaMenu(page);
      const next = button(page, 'Continua');
      await expect(next).toBeEnabled();
      await next.press('Enter');
      const toggle = panel.getByRole('switch');
      await expect(toggle).toBeChecked({ checked: !covered });
      const current = panel.locator('figure').first();
      await expect(current).toContainText(
        covered ? 'Copertina nei file' : 'Nessuna copertina nei file'
      );
      if (covered) await toggle.press('Space');
      const save = button(page, 'Importa metadati e copertina');
      await save.press('Enter');
      await expect(panel).toBeHidden();
      await expect(page.locator('.hero .art img')).toHaveAttribute('src', /v=imported/);
      await viaMenu(page);
      await expect(next).toBeEnabled();
      await next.press('Enter');
      await expect(current).toContainText('Copertina attuale da Open Library');
      await expect(toggle).toBeChecked();
      await panel.getByRole('combobox').press('Enter');
      await page.keyboard.press('End');
      await page.keyboard.press('Enter');
      await expect(panel.locator('figure').last().locator('img')).toHaveAttribute(
        'src',
        '/api/openlibrary/covers/94?size=256'
      );
      await expect(toggle).toBeChecked();
      const refreshed = page.waitForResponse(/\/api\/audiobooks\/\d+$/);
      await save.press('Enter');
      await expect(panel).toBeHidden();
      await refreshed;
      expect(imports[1]).toMatchObject({ edition_id: 'OL2M', use_cover: true });
    }
  );
}

test('only turning off an available cover restores the file image and its color', async ({
  page
}) => {
  const { imports, provider } = await bookPage(page, true, 'admin', true);
  const image = page.locator('.hero .art img');
  const ambient = page.locator('.hero .ambient');
  const panel = page.getByRole('dialog');
  const toggle = panel.getByRole('switch');
  async function compare(index = 0) {
    await viaMenu(page);
    await expect(button(page, 'Continua')).toBeEnabled();
    const work = panel.getByRole('radio').nth(index);
    await work.press('Space');
    await work.press('Enter');
    await expect(toggle).toBeVisible();
  }
  async function save(cover: boolean) {
    const refreshed = page.waitForResponse(/\/api\/audiobooks\/\d+$/);
    await button(page, cover ? 'Importa metadati e copertina' : 'Importa metadati').press('Enter');
    await expect(panel).toBeHidden();
    await refreshed;
    expect(imports.at(-1)?.use_cover).toBe(cover);
    await expect(image).toHaveAttribute('src', /v=imported/);
    await expect(ambient).toHaveCSS('--ambient', '#202060');
  }
  await compare();
  await toggle.press('Space');
  await save(true);

  await compare(2);
  await expect(toggle).toBeDisabled();
  await expect(toggle).toHaveAccessibleDescription('La copertina attuale verrà mantenuta.');
  await save(false);
  await expect(page.getByText('Metadati importati da Open Library: Il faro')).toBeVisible();

  await compare(1);
  await expect(toggle).toBeChecked();
  provider.failCover = true;
  await save(true);
  await expect(
    page.getByText('Metadati aggiornati. Impossibile importare la copertina da Open Library.')
  ).toBeVisible();

  await compare();
  await expect(toggle).toBeChecked();
  await expect(toggle).toHaveAccessibleDescription(/ripristinare la copertina nei file/);
  await toggle.press('Space');
  await checkA11y(page);
  await button(page, 'Importa metadati').press('Enter');
  await expect(panel).toBeHidden();
  await expect(image).toHaveAttribute('src', /v=cover/);
  await expect(ambient).toHaveCSS('--ambient', '#602020');
});

test.describe('English', () => {
  test.use({ locale: 'en-US' });

  test('reports partial success when the requested cover cannot be imported', async ({ page }) => {
    const { provider } = await bookPage(page);
    provider.failCover = true;
    await page.getByRole('button', { name: 'Search metadata' }).press('Enter');
    await expect(button(page, 'Continue')).toBeEnabled();
    await button(page, 'Continue').press('Enter');
    await button(page, 'Import metadata and cover').press('Enter');
    await expect(page.getByRole('dialog')).toBeHidden();
    await expect(
      page.getByText('Metadata updated. The cover could not be imported from Open Library.')
    ).toBeVisible();
    await expect(page.locator('.plot')).toContainText('La luce del faro');
  });
});

for (const scenario of ['no cover on first import', 'kept cover', 'failed download']) {
  test('refresh reports the actual cover outcome with ' + scenario, async ({ page }) => {
    const { imports, provider } = await bookPage(page);
    const panel = page.getByRole('dialog');
    const failed = scenario === 'failed download';
    const imported = scenario !== 'no cover on first import';
    const image = page.locator('.hero .art img');
    const synopsis = page.locator('.hero .plot');
    if (imported) {
      await viaMenu(page);
      await expect(button(page, 'Continua')).toBeEnabled();
      await button(page, 'Continua').press('Enter');
      await button(page, 'Importa metadati e copertina').press('Enter');
      await expect(panel).toBeHidden();
      await expect(image).toHaveAttribute('src', /v=imported/);
    }
    if (!failed) {
      provider.plot = 'Trama senza nuova copertina';
      await viaMenu(page);
      await expect(button(page, 'Continua')).toBeEnabled();
      const work = panel.getByRole('radio').nth(2);
      await work.press('Space');
      await work.press('Enter');
      await expect(panel.getByRole('switch')).toBeDisabled();
      await button(page, 'Importa metadati').press('Enter');
      await expect(panel).toBeHidden();
      await expect(synopsis).toContainText(provider.plot);
      expect(imports.at(-1)).toMatchObject({ work_id: 'OL3W', use_cover: false });
    }

    provider.failCover = failed;
    provider.plot = 'Trama aggiornata';
    await viaMenu(page);
    const refresh = button(page, 'Aggiorna da Open Library');
    await expect(refresh).toBeEnabled();
    await refresh.press('Enter');
    await expect(panel).toBeHidden();
    await expect(synopsis).toContainText(provider.plot);
    expect(imports.at(-1)).toMatchObject({
      work_id: failed ? 'OL1W' : 'OL3W',
      use_cover: true,
      refresh: true
    });
    const warning = page.getByText(
      'Metadati aggiornati. Impossibile importare la copertina da Open Library.',
      { exact: true }
    );
    const success = page.getByText('Metadati aggiornati da Open Library.', { exact: true });
    await expect(failed ? warning : success).toBeVisible();
    await expect(failed ? success : warning).toHaveCount(0, withinToastLife);
    if (imported) await expect(image).toHaveAttribute('src', /v=imported/);
    else await expect(image).toHaveCount(0);
  });
}
