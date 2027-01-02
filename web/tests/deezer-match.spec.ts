import type { Locator, Page } from '@playwright/test';
import { compare, fakeDeezer, fakeMatch, fakePreview, found, matching } from './deezer-fake';
import { checkA11y, expect, test } from './fixtures';

// Step 3 of "Metadati da Deezer", "Abbina i brani", by keyboard only, as the
// admin of the test server (tests/server.sh), against a fake Deezer (tests/deezer-fake.ts).
// "Due rive" has no cover: its images answer 404, and the browser reports it.
test.use({ locale: 'it-IT', expectedErrors: [/status of 404/] });

/** The panel at step 3 for the first result, reached from the keyboard. */
async function match(page: Page): Promise<Locator> {
  const panel = await compare(page);
  await expect(panel.getByRole('button', { name: 'Continua: abbina i brani' })).toBeEnabled();
  await panel.getByRole('button', { name: 'Continua: abbina i brani' }).focus();
  await page.keyboard.press('Enter');
  await expect(panel.getByRole('listitem').filter({ hasText: 'Abbina i brani' })).toHaveAttribute(
    'aria-current',
    'step'
  );
  await expect(panel.getByRole('button', { name: 'Abbina di nuovo in automatico' })).toBeFocused();
  return panel;
}

/** The row of the file `name` in the table "Abbinamento dei brani". */
function row(panel: Locator, name: string): Locator {
  return panel
    .getByRole('table', { name: 'Abbinamento dei brani' })
    .getByRole('row')
    .filter({ has: panel.page().getByRole('rowheader', { name: new RegExp(`^${name}`) }) });
}

/** The menu open: the one closing can still be on the page. */
const menu = (page: Page) => page.locator('[role="listbox"][data-state="open"]');

/** Chooses for the file `name` the option that `keys` reach from the one chosen, by keyboard. */
async function pick(page: Page, panel: Locator, name: string, keys: string[]) {
  await panel.getByRole('combobox', { name: new RegExp(`^Brano di Deezer per ${name}`) }).focus();
  await page.keyboard.press('Enter');
  await expect(menu(page)).toBeVisible();
  for (const key of keys) await page.keyboard.press(key);
  await page.keyboard.press('Enter');
  await expect(menu(page)).toHaveCount(0);
}

test('the files match by themselves, and the user changes the matches by keyboard', async ({
  page
}) => {
  await fakeDeezer(page, found);
  await fakePreview(page);
  const asked = await fakeMatch(page);
  const panel = await match(page);
  const summary = panel.getByText(/file abbinati/);
  await expect(summary).toHaveText(
    '2 di 4 file abbinati · 1 da controllare · 1 senza abbinamento. Il brano viene scelto dal titolo, dal nome del file o dalla durata. Cambia la scelta con il menu.'
  );
  // Step 2 asks for the matches for its row "Brani", then step 3.
  expect(asked).toEqual([{ deezer_album_id: 1 }, { deezer_album_id: 1 }]);
  await expect(row(panel, '01 - Prima.flac')).toContainText('Stesso titolo');
  await expect(row(panel, 'traccia2.flac')).toContainText('Stessa durata');
  await expect(row(panel, 'audio_03.flac')).toContainText('Durata vicina');
  await expect(row(panel, 'audio_03.flac')).toContainText('+5 s');
  await expect(row(panel, 'bonus.flac')).toContainText('Non abbinato');
  await expect(row(panel, 'bonus.flac')).toContainText('Scegli un brano');
  const extras = panel.getByText(/non è tra i tuoi file/);
  await expect(extras).toHaveText(
    '1 brano di Deezer non è tra i tuoi file: Quarta. Non verranno aggiunti alla libreria.'
  );
  const anyway = panel.getByRole('button', { name: 'Importa comunque' });
  await expect(anyway).toBeVisible();
  await checkA11y(page);

  // The bonus file gets the track left over.
  await pick(page, panel, 'bonus.flac', ['ArrowUp']);
  await expect(row(panel, 'bonus.flac')).toContainText('4. Quarta');
  await expect(row(panel, 'bonus.flac')).toContainText('Scelto da te');
  await expect(summary).toContainText('3 di 4 file abbinati · 1 da controllare.');
  await expect(extras).toBeHidden();

  // A track already used moves: the file that had it has none.
  await panel.getByRole('combobox', { name: /^Brano di Deezer per audio_03\.flac/ }).focus();
  await page.keyboard.press('Enter');
  await expect(menu(page).getByRole('option', { name: /^1\. Prima/ })).toContainText(
    'già usato da 01 - Prima.flac'
  );
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Enter');
  await expect(row(panel, 'audio_03.flac')).toContainText('1. Prima');
  await expect(row(panel, '01 - Prima.flac')).toContainText('Non abbinato');
  await expect(summary).toContainText('3 di 4 file abbinati · 1 senza abbinamento.');
  await expect(extras).toHaveText(
    '1 brano di Deezer non è tra i tuoi file: Terza. Non verranno aggiunti alla libreria.'
  );

  // Every file with a track of its own: the import takes the cover of Deezer too.
  await pick(page, panel, '01 - Prima.flac', ['ArrowUp', 'ArrowUp']);
  await expect(row(panel, '01 - Prima.flac')).toContainText('3. Terza');
  await expect(summary).toContainText('4 di 4 file abbinati.');
  await expect(panel.getByRole('button', { name: 'Importa metadati e copertina' })).toBeVisible();
  await checkA11y(page);

  // "Abbina di nuovo in automatico" drops the choices.
  await panel.getByRole('button', { name: 'Abbina di nuovo in automatico' }).focus();
  await page.keyboard.press('Enter');
  await expect(summary).toContainText(
    '2 di 4 file abbinati · 1 da controllare · 1 senza abbinamento.'
  );
  await expect(row(panel, '01 - Prima.flac')).toContainText('Stesso titolo');

  // "Indietro" goes back to step 2; "Importa comunque" imports and closes the panel.
  await panel.getByRole('button', { name: 'Indietro' }).focus();
  await page.keyboard.press('Enter');
  await expect(panel.getByRole('button', { name: 'Sostituisci con Deezer' })).toBeFocused();
  await expect(panel.getByRole('button', { name: 'Continua: abbina i brani' })).toBeEnabled();
  await panel.getByRole('button', { name: 'Continua: abbina i brani' }).focus();
  await page.keyboard.press('Enter');
  await expect(anyway).toBeEnabled();
  await anyway.focus();
  await page.keyboard.press('Enter');
  await expect(panel).toBeHidden();
});

test('a track used by another file of the same name says so', async ({ page }) => {
  await fakeDeezer(page, found);
  await fakePreview(page);
  await fakeMatch(page, { twins: true });
  const panel = await match(page);
  // The second "01.flac", on another disc, has the track "2. Seconda"; the first has "1. Prima".
  await panel
    .getByRole('combobox', { name: /^Brano di Deezer per 01\.flac/ })
    .nth(1)
    .focus();
  await page.keyboard.press('Enter');
  await expect(menu(page).getByRole('option', { name: /^1\. Prima/ })).toContainText(
    'già usato da 01.flac'
  );
  await expect(menu(page).getByRole('option', { name: /^2\. Seconda/ })).not.toContainText(
    'già usato'
  );
  await page.keyboard.press('Escape');
});

test('the choices of step 3 do not follow another Deezer album', async ({ page }) => {
  await fakeDeezer(page, found);
  await fakePreview(page);
  // Every title of the second result matches.
  await page.route('**/api/albums/*/deezer/match', (route) => {
    const { deezer_album_id: id } = route.request().postDataJSON() as { deezer_album_id: number };
    return route.fulfill({ json: matching(id, { same: id === 2 }) });
  });
  const panel = await match(page);
  await pick(page, panel, 'bonus.flac', ['ArrowUp']);
  await expect(row(panel, 'bonus.flac')).toContainText('Scelto da te');

  // Back to the results: the second one goes to step 2 without the choice made for the first.
  for (const step of ['Confronta', 'Cerca']) {
    await panel.getByRole('button', { name: 'Indietro' }).focus();
    await page.keyboard.press('Enter');
    await expect(panel.getByRole('listitem').filter({ hasText: step })).toHaveAttribute(
      'aria-current',
      'step'
    );
  }
  await expect(panel.getByRole('radio').first()).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(panel.getByText(/Tutti e 4 i titoli coincidono/)).toBeVisible();
  await expect(panel.getByRole('button', { name: 'Importa metadati', exact: true })).toBeVisible();
});

test.describe('Deezer unreachable', () => {
  // The browser reports the 502 of the fake.
  test.use({ expectedErrors: [/status of (404|502)/] });

  test('says so, and "Riprova" matches again', async ({ page }) => {
    await fakeDeezer(page, found);
    await fakePreview(page);
    // Step 2 shows the numbers of tracks without the matches; step 3 says Deezer did not answer.
    await fakeMatch(page, { fail: 2 });
    const panel = await match(page);
    const alert = panel.getByRole('alert');
    await expect(alert).toContainText('Deezer non risponde');
    await checkA11y(page);
    await alert.getByRole('button', { name: 'Riprova' }).click();
    await expect(row(panel, 'bonus.flac')).toContainText('Non abbinato');
  });
});
