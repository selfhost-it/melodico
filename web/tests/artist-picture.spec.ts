import { deezerOn } from './deezer-fake';
import { checkA11y, expect, signIn, test } from './fixtures';

// "Cerca immagine" by keyboard only, as the admin of the test server
// (tests/server.sh, synthlib "edge": no artist has a picture), against a fake Deezer.
test.use({ locale: 'it-IT' });

const found = [
  { id: 30, name: 'Lena Varo', albums: 12 },
  { id: 31, name: 'Lena Varo Quartet', albums: 2 }
];

test('an artist without a picture takes the one chosen on Deezer', async ({ page }) => {
  await deezerOn(page, true);
  const asked: string[] = [];
  await page.route('**/api/artists/*/deezer/search', async (route) => {
    const q = (route.request().postDataJSON() as { q?: string }).q ?? '';
    asked.push(q);
    await route.fulfill({ json: { query: q || 'Lena Varo', results: q ? found.slice(1) : found } });
  });
  // The icon of the app stands for the pictures.
  await page.route('**/api/deezer/artists/*/picture?**', (route) =>
    route.fulfill({ contentType: 'image/png', path: 'static/icon-192.png' })
  );
  const chosen: unknown[] = [];
  await page.route('**/api/artists/*/image', (route) => {
    chosen.push(route.request().postDataJSON());
    return route.fulfill({ status: 204 });
  });
  await signIn(page);
  // The cards: the view of the admin's preferences may be the list.
  await page.goto('/artists?view=grid');

  const open = page.getByRole('button', { name: 'Cerca immagine di Lena Varo' }).last();
  await open.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Immagine di Lena Varo' });
  const field = dialog.getByRole('searchbox', { name: 'Nome da cercare su Deezer' });
  await expect(field).toBeFocused();
  await expect(field).toHaveValue('Lena Varo');
  await expect(dialog.getByRole('radio')).toHaveCount(2);
  await expect(dialog.getByText('melodico non è affiliato a Deezer.')).toBeVisible();
  await checkA11y(page);

  // Other words search again.
  await field.fill('Quartet');
  await page.keyboard.press('Enter');
  await expect(dialog.getByRole('radio')).toHaveCount(1);
  expect(asked).toEqual(['', 'Quartet']);
  await field.fill('');
  await page.keyboard.press('Enter');
  await expect(dialog.getByRole('radio')).toHaveCount(2);

  // The arrows choose, "Usa questa immagine" sets it.
  await dialog.getByRole('radio').first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(dialog.getByRole('radio', { name: /Lena Varo Quartet/ })).toBeFocused();
  await dialog.getByRole('button', { name: 'Usa questa immagine' }).focus();
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  await expect(page.getByText('Immagine di Lena Varo impostata')).toBeVisible();
  expect(chosen).toEqual([{ deezer_artist_id: 31 }]);
});

test('with Deezer off, no artist shows "Cerca immagine"', async ({ page }) => {
  await deezerOn(page, false);
  await signIn(page);
  await page.goto('/artists');
  await expect(page.getByRole('link', { name: 'Lena Varo' }).last()).toBeVisible();
  await expect(page.getByRole('button', { name: /^Cerca immagine/ })).toHaveCount(0);
});
