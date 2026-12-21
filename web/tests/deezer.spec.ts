import {
  albumMenu,
  deezerOn,
  fakeDeezer,
  fakeMatch,
  fakePreview,
  found,
  openPanel
} from './deezer-fake';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';

// Step 1 of "Metadati da Deezer", by keyboard only, as the
// admin of the test server (tests/server.sh). Deezer is a fake: the browser answers the search of the
// server with recorded results, so nothing leaves the machine.
// "Due rive" has no cover: its menu head answers 404, and the browser reports it.
test.use({ locale: 'it-IT', expectedErrors: [/status of 404/] });

test('the results: the best match first, chosen with the arrows', async ({ page }) => {
  const asked = await fakeDeezer(page, found, found.slice(0, 1));
  // The test ends at step 2, which asks for the preview and the matches: fakes too.
  await fakePreview(page);
  await fakeMatch(page);
  const panel = await openPanel(page);
  const field = panel.getByRole('searchbox', { name: 'Parole da cercare su Deezer' });
  await expect(field).toHaveValue('Lago Nero Due rive');
  await expect(panel.getByText('3 risultati per «Lago Nero Due rive»')).toBeVisible();
  const radios = panel.getByRole('radiogroup', { name: 'Risultati di Deezer' }).getByRole('radio');
  await expect(radios).toHaveCount(3);
  await expect(radios.first()).toContainText('Corrispondenza 96%');
  await expect(radios.first()).toContainText('4 durate su 4 coincidono con i tuoi file');
  await expect(radios.first()).toContainText('2019 · Album · 4 brani · Etichetta Sintetica');
  await expect(radios.first().locator('img')).toHaveAttribute(
    'src',
    '/api/deezer/albums/1/cover?size=128'
  );
  await expect(radios.first()).toHaveAttribute('aria-checked', 'true');
  await expect(panel.getByRole('listitem').filter({ hasText: 'Cerca' })).toHaveAttribute(
    'aria-current',
    'step'
  );
  await checkA11y(page);

  // Tab goes past "Cerca" to the chosen result; the arrows choose another one.
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(radios.first()).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(radios.nth(1)).toBeFocused();
  await expect(radios.nth(1)).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await expect(radios.nth(2)).toHaveAttribute('aria-checked', 'true');

  // Other words: Enter in the field searches with them.
  await field.focus();
  await field.fill('https://www.deezer.com/it/album/1');
  await page.keyboard.press('Enter');
  await expect(
    panel.getByText('1 risultato per «https://www.deezer.com/it/album/1»')
  ).toBeVisible();
  expect(asked).toEqual(['', 'https://www.deezer.com/it/album/1']);

  // Enter on a result is "Continua": step 2 (tests/deezer-compare.spec.ts).
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(radios.first()).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(panel.getByRole('listitem').filter({ hasText: 'Confronta' })).toHaveAttribute(
    'aria-current',
    'step'
  );
});

test('words pasted while the default search runs stay, and Enter searches with them', async ({
  page
}) => {
  const asked = await fakeDeezer(page, found.slice(0, 1), found);
  // The default search answers only once the user has pasted a link.
  let release!: () => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route('**/api/albums/*/deezer/search', async (route) => {
    await held;
    await route.fallback();
  });
  const panel = await openPanel(page);
  const field = panel.getByRole('searchbox', { name: 'Parole da cercare su Deezer' });
  const link = 'https://www.deezer.com/it/album/1';
  await field.fill(link);
  await expect(panel.getByRole('button', { name: 'Cerca', exact: true })).toBeEnabled();
  release();
  await expect(panel.getByText('1 risultato per «Lago Nero Due rive»')).toBeVisible();
  await expect(field).toHaveValue(link);
  await field.focus();
  await page.keyboard.press('Enter');
  await expect(panel.getByText(`3 risultati per «${link}»`)).toBeVisible();
  expect(asked).toEqual(['', link]);
});

test('no album found: the advice of the design, and no "Continua"', async ({ page }) => {
  await fakeDeezer(page, []);
  const panel = await openPanel(page);
  await expect(panel.getByText('Nessun album trovato su Deezer')).toBeVisible();
  await expect(
    panel.getByText('Prova con meno parole: solo l’artista oppure solo il titolo.')
  ).toBeVisible();
  await expect(panel.getByRole('button', { name: 'Continua' })).toHaveCount(0);
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(panel).toBeHidden();
  await expect(
    page.getByRole('button', { name: 'Altre azioni per Due rive', exact: true })
  ).toBeFocused();
});

test('the album page has no button of its own for Deezer, and no undo before an import', async ({
  page
}) => {
  await fakeDeezer(page, found);
  await signIn(page);
  const id = await albumId(page, 'Due rive');
  await page.goto(`/albums/${id}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Due rive' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Cerca metadati' })).toHaveCount(0);
  await albumMenu(page);
  await expect(page.getByRole('menuitem', { name: 'Cerca metadati' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Annulla importazione Deezer' })).toHaveCount(0);
  await checkA11y(page);
});

test.describe('Deezer unreachable', () => {
  // The browser reports the 502 of the fake.
  test.use({ expectedErrors: [/status of (404|502)/] });

  test('says so, and "Riprova" searches again', async ({ page }) => {
    await fakeDeezer(page, 502, found);
    const panel = await openPanel(page);
    const alert = panel.getByRole('alert');
    await expect(alert).toContainText('Deezer non risponde');
    await expect(alert).toContainText('I tuoi file non sono stati modificati.');
    await checkA11y(page);
    const retry = alert.getByRole('button', { name: 'Riprova' });
    await retry.focus();
    await page.keyboard.press('Enter');
    await expect(panel.getByRole('radio')).toHaveCount(3);
    const cancel = panel.getByRole('button', { name: 'Annulla' });
    await cancel.focus();
    await page.keyboard.press('Enter');
    await expect(panel).toBeHidden();
  });
});

test('"Cerca metadati" is on the Folders page of an album too', async ({ page }) => {
  await fakeDeezer(page, found);
  await signIn(page);
  await albumId(page, 'Due rive');
  await page.goto('/settings/library/music/Lago Nero/2019 – Due rive');
  const metadata = page.getByRole('region', { name: 'Metadati' });
  await metadata.getByRole('button', { name: 'Cerca metadati' }).click();
  await expect(
    page.getByRole('dialog', { name: 'Metadati da Deezer' }).getByRole('radio')
  ).toHaveCount(3);
  await checkA11y(page);
});

test('without Deezer on there is no "Cerca metadati"', async ({ page }) => {
  await deezerOn(page, false);
  await signIn(page);
  const id = await albumId(page, 'Due rive');
  await page.goto(`/albums/${id}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Due rive' })).toBeVisible();
  await albumMenu(page);
  await expect(page.getByRole('menuitem', { name: 'Vai all’artista' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Cerca metadati' })).toHaveCount(0);
});
