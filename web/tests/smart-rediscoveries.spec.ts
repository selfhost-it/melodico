import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { tracksWithoutCovers } from './library';

const headers = { 'sec-fetch-site': 'same-origin' };

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    test.use({ locale });
    const it = locale === 'it-IT';
    test('Rediscoveries shows older plays in rating order and supports a shorter period', async ({
      page
    }) => {
      await newUser(page, 'rediscover');
      const [old, recent, rated, other] = await tracksWithoutCovers(page, 4);
      const play = async (id: number, days: number) => {
        const answer = await page.request.post('/api/plays', {
          headers,
          data: {
            track_id: id,
            played_at: Math.floor(Date.now() / 1000) - days * 86400,
            listened_ms: 1000
          }
        });
        expect(answer.status()).toBe(204);
      };
      await play(old.id, 100);
      await play(recent.id, 1);
      await play(rated.id, 10);
      const rating = await page.request.put(`/api/ratings/track/${rated.id}`, {
        headers,
        data: { rating: 3 }
      });
      expect(rating.status()).toBe(204);

      const preset = it ? 'Riscoperte' : 'Rediscoveries';
      const names = page
        .getByRole('table', { name: it ? 'Brani della playlist' : 'Playlist tracks' })
        .locator('.name');
      const period = page.getByRole('combobox', {
        name: it ? /Valore della regola 2/ : /Value of rule 2/
      });
      const choose = async () => {
        await page.goto('/playlists/new-smart');
        await page.getByRole('button', { name: preset, exact: true }).click();
        await expect(page.getByRole('heading', { level: 1 })).toHaveText(preset);
        await expect(period).toContainText(it ? '3 mesi' : '3 months');
      };
      const week = async () => {
        await period.click();
        await page.getByRole('option', { name: it ? '7 giorni' : '7 days', exact: true }).click();
      };
      await choose();
      await expect(names).toHaveText([old.title]);
      await checkA11y(page);
      await week();
      await expect(names).toHaveText([rated.title, old.title]);
      await newUser(page, 'other-plays');
      await play(other.id, 15);
      await choose();
      await week();
      await expect(names).toHaveText([other.title]);
    });
  });
}

test.describe('late genres', () => {
  test.use({ locale: 'it-IT' });

  test('a late genre list keeps the chosen period and name', async ({ page }) => {
    await newUser(page, 'late-genres');
    const release = Promise.withResolvers<void>();
    await page.route('**/api/genres', async (route) => {
      await release.promise;
      await route.continue();
    });
    await page.goto('/playlists/new-smart');
    const period = page.getByRole('combobox', { name: /Valore della regola 2/ });
    await page.getByRole('button', { name: 'Riscoperte', exact: true }).click();
    await period.click();
    await page.getByRole('option', { name: '7 giorni', exact: true }).click();
    await page.getByRole('button', { name: 'Rinomina' }).click();
    await page.getByRole('textbox', { name: 'Nome della playlist' }).fill('Vecchi ascolti');
    await page.keyboard.press('Enter');
    release.resolve();
    await expect(page.getByRole('button', { name: '★★★★ Elettronica' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Vecchi ascolti');
    await expect(period).toContainText('7 giorni');
  });
});
