import { newUser } from './accounts';
import { expect, test } from './fixtures';

test.use({ expectedErrors: [/status of 404/] });

test('Tracks filters keep keyboard focus and the previous selection in history', async ({
  page
}) => {
  await newUser(page, 'filter-keys');
  await page.goto('/tracks');
  const status = page.getByRole('group', { name: 'Filter by status' });
  const favorites = status.getByRole('button', { name: /^Favorites/ });
  await favorites.press('Space');
  await expect(page).toHaveURL('/tracks?status=favorites');
  await expect(page.getByText('No tracks match these filters.')).toBeVisible();
  await expect(favorites).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(status.getByRole('button', { name: /^Rated/ })).toBeFocused();
  await page.goBack();
  await expect(page).toHaveURL('/tracks');
  await expect(status.getByRole('button', { name: /^All/ })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});

test('Back skips a Tracks address with filters the listener cannot use', async ({ page }) => {
  await newUser(page, 'filter-back', 'listener');
  await page.goto('/albums');
  const albums = page.getByRole('heading', { level: 1, name: 'Albums' });
  await expect(albums).toBeVisible();
  await page.goto('/tracks?status=favorites&sort=rating');
  await expect(page).toHaveURL('/tracks');
  await expect(page.getByRole('table', { name: 'Tracks' })).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL('/albums');
  await expect(albums).toBeVisible();
});

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    test.use({ locale });
    test('the original Tracks sort notice stays accurate after choosing Rediscoveries', async ({
      page
    }) => {
      const it = locale === 'it-IT';
      await newUser(page, 'draft-notice');
      await page.goto('/playlists/new-smart?quality=lossless&sort=album');
      const sort = page.getByRole('combobox', { name: it ? /^Ordina per/ : /^Sort by/ });
      await expect(sort).toContainText(it ? 'artista e album' : 'artist and album');
      await page
        .getByRole('button', { name: it ? 'Riscoperte' : 'Rediscoveries', exact: true })
        .click();
      await expect(sort).toContainText(it ? 'voto più alto' : 'highest rating');
      await expect(
        page.getByText(it ? /Il filtro Lossless/ : /Lossless includes Hi-Res/)
      ).toContainText(
        it
          ? 'L’ordine iniziale della bozza è «artista e album»'
          : 'The draft initially uses “artist and album”'
      );
    });
  });
}
