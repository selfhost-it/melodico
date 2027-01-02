import type { Locator, Page } from '@playwright/test';
import {
  compare,
  fakeDeezer,
  fakeMatch,
  fakePreview,
  found,
  matching,
  preview
} from './deezer-fake';
import { checkA11y, expect, test } from './fixtures';

// Step 2 of "Metadati da Deezer", "Confronta", by keyboard only, as the admin
// of the test server (tests/server.sh), against a fake Deezer (tests/deezer-fake.ts).
// "Due rive" has no cover: its images answer 404, and the browser reports it.
test.use({ locale: 'it-IT', expectedErrors: [/status of 404/] });

/** The cells of the row of `field` in the table "Confronto dei dati". */
function row(panel: Locator, field: string): Locator {
  return panel
    .getByRole('table', { name: 'Confronto dei dati' })
    .getByRole('row')
    .filter({ has: panel.page().getByRole('rowheader', { name: field, exact: true }) });
}

test('the table follows the mode, and the cover is a choice', async ({ page }) => {
  await fakeDeezer(page, found);
  const asked = await fakePreview(page);
  await fakeMatch(page);
  const panel = await compare(page);
  const replace = panel.getByRole('button', { name: 'Sostituisci con Deezer' });
  const fill = panel.getByRole('button', { name: 'Completa solo i campi vuoti' });
  await expect(replace).toBeFocused();
  await expect(replace).toHaveAttribute('aria-pressed', 'true');
  await expect(
    panel.getByText('Hai cercato su Deezer: di base i suoi dati sostituiscono quelli dei file.')
  ).toBeVisible();
  await expect(row(panel, 'Data di uscita')).toContainText('2019');
  await expect(row(panel, 'Data di uscita')).toContainText('10 maggio 2019');
  await expect(row(panel, 'Data di uscita')).toContainText('Sostituito');
  await expect(row(panel, 'Etichetta')).toContainText('vuoto');
  await expect(row(panel, 'Etichetta')).toContainText('Aggiunto');
  await expect(row(panel, 'Titolo')).toContainText('Uguale');
  await expect(row(panel, 'Brani')).toContainText(
    '4 file e 4 brani su Deezer: 2 abbinati da soli, 1 da controllare, 1 senza abbinamento'
  );
  await expect(panel.getByText('Copertina in libreria · 600 × 600')).toBeVisible();
  await expect(panel.getByText('Deezer · 1000 × 1000')).toBeVisible();
  const cover = panel.getByRole('switch', { name: 'Usa la copertina di Deezer' });
  await expect(cover).toBeChecked();
  await checkA11y(page);

  // "Completa solo i campi vuoti": the values of the files stay, Deezer fills the empty ones.
  await page.keyboard.press('Tab');
  await expect(fill).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(fill).toHaveAttribute('aria-pressed', 'true');
  await expect(
    panel.getByText('I dati già presenti nei file restano. Deezer riempie solo i campi vuoti.')
  ).toBeVisible();
  await expect(row(panel, 'Data di uscita')).toContainText('Resta il tuo');
  await expect(row(panel, 'Generi')).toContainText('Resta il tuo');
  await expect(row(panel, 'Etichetta')).toContainText('Aggiunto');
  expect(asked).toEqual([
    { deezer_album_id: 1, mode: 'replace' },
    { deezer_album_id: 1, mode: 'fill' }
  ]);

  // The cover of Deezer is a choice of the user.
  await cover.focus();
  await page.keyboard.press('Space');
  await expect(cover).not.toBeChecked();

  // "Indietro" goes back to the results, the chosen one focused; the choices stay.
  await panel.getByRole('button', { name: 'Indietro' }).focus();
  await page.keyboard.press('Enter');
  await expect(panel.getByRole('radio').first()).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(fill).toHaveAttribute('aria-pressed', 'true');
  await expect(cover).not.toBeChecked();

  // "Continua: abbina i brani" goes to step 3 (tests/deezer-match.spec.ts).
  await expect(panel.getByRole('button', { name: 'Continua: abbina i brani' })).toBeEnabled();
  await panel.getByRole('button', { name: 'Continua: abbina i brani' }).focus();
  await page.keyboard.press('Enter');
  await expect(panel.getByRole('listitem').filter({ hasText: 'Abbina i brani' })).toHaveAttribute(
    'aria-current',
    'step'
  );
});

test('every title matches: the import needs no step 3', async ({ page }) => {
  await fakeDeezer(page, found);
  await fakePreview(page);
  await fakeMatch(page, { same: true });
  const panel = await compare(page);
  await expect(row(panel, 'Brani')).toContainText('Tutti e 4 i titoli coincidono');
  const importNow = panel.getByRole('button', { name: 'Importa metadati e copertina' });
  await expect(importNow).toBeVisible();
  await expect(panel.getByRole('button', { name: 'Continua: abbina i brani' })).toHaveCount(0);
  await checkA11y(page);

  // "Importato": the panel closes and a toast tells what the import did;
  // its "Annulla" restores the values of the files.
  const restored: string[] = [];
  await page.route('**/api/albums/*/deezer/restore', (route) => {
    restored.push(route.request().method());
    return route.fulfill({ status: 204 });
  });
  await importNow.focus();
  await page.keyboard.press('Enter');
  await expect(panel).toBeHidden();
  const status = page.getByRole('status').filter({
    hasText: 'Metadati e copertina importati da Deezer: Due rive'
  });
  await expect(status).toBeVisible();
  await checkA11y(page);
  await status.getByRole('button', { name: 'Annulla' }).click();
  await expect(page.getByText('Importazione da Deezer annullata')).toBeVisible();
  expect(restored).toEqual(['POST']);
});

test.describe('Deezer unreachable', () => {
  // The browser reports the 502 of the fake.
  test.use({ expectedErrors: [/status of (404|502)/] });

  test('says so, and "Riprova" compares again; no cover in the files', async ({ page }) => {
    await fakeDeezer(page, found);
    await fakePreview(page, { fileCover: false, fail: 1 });
    await fakeMatch(page);
    const panel = await compare(page);
    const alert = panel.getByRole('alert');
    await expect(alert).toContainText('Deezer non risponde');
    await checkA11y(page);
    await alert.getByRole('button', { name: 'Riprova' }).click();
    await expect(row(panel, 'Etichetta')).toContainText('Aggiunto');
    await expect(panel.getByText('Nessuna copertina in libreria')).toBeVisible();
  });
});

async function imported(page: Page) {
  await fakeDeezer(page, found);
  await page.route('**/api/albums/*/deezer/preview', async (route) => {
    const { mode } = route.request().postDataJSON();
    const json = preview(1, mode);
    for (const field of json.fields) {
      field.file = field.deezer;
      field.outcome = field.result === field.file ? 'same' : 'replaced';
    }
    await route.fulfill({ json });
  });
}

test('matching album fields alone cannot confirm the track titles', async ({ page }) => {
  await imported(page);
  const gate = Promise.withResolvers<void>();
  await page.route('**/api/albums/*/deezer/match', async (route) => {
    await gate.promise;
    await route.fulfill({ json: matching(1) });
  });
  const panel = await compare(page);
  const status = panel.getByText('I metadati sono già aggiornati');
  try {
    await expect(row(panel, 'Brani')).toContainText('Uguale');
    await expect(status).toHaveCount(0);
  } finally {
    gate.resolve();
  }
  await expect(row(panel, 'Brani')).toContainText('1 da controllare');
  await expect(status).toHaveCount(0);
});

test('the comparison shows current library values and what switching to fill would restore', async ({
  page
}) => {
  await imported(page);
  await fakeMatch(page, { same: true });
  const panel = await compare(page);
  await expect(panel.getByRole('columnheader', { name: 'In libreria' })).toBeVisible();
  const status = panel.getByText('I metadati sono già aggiornati');
  await expect(status).toBeVisible();
  const date = row(panel, 'Data di uscita');
  await expect(date.getByRole('cell').first()).toHaveText('10 maggio 2019');
  await expect(date.getByRole('cell').last()).toHaveText('Uguale');
  await expect(row(panel, 'Etichetta')).toContainText('Uguale');
  await expect(row(panel, 'Generi')).toContainText('Uguale');
  await checkA11y(page);

  await panel.getByRole('button', { name: 'Completa solo i campi vuoti' }).click();
  await expect(date.getByRole('cell').last()).toContainText('2019');
  await expect(row(panel, 'Generi').getByRole('cell').last()).toContainText('Ambient');
  await expect(status).toHaveCount(0);
  await panel.getByRole('button', { name: 'Sostituisci con Deezer' }).click();
  await expect(status).toBeVisible();
});
