import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';

type Named = { id: number; name: string };
type Rule = { field: string; value: number[] | number | null };

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    const it = locale === 'it-IT';
    test.use({ locale, viewport: { width: 320, height: 750 } });
    test('search, tick and save artists with the keyboard on a small screen', async ({ page }) => {
      await newUser(page, 'smart-many');
      const artists = async (): Promise<Named[]> =>
        (await page.request.get('/api/smart/artists')).json();
      await expect.poll(async () => (await artists()).length).toBeGreaterThan(1);
      const [first, second] = await artists();
      const requests: Rule[][] = [];
      page.on('request', (request) => {
        if (request.url().includes('/api/smart/preview'))
          requests.push(request.postDataJSON().rules as Rule[]);
      });
      await page.goto('/playlists/new-smart');
      await page.getByRole('button', { name: it ? 'Mai ascoltati' : 'Never played' }).click();
      const save = page.getByRole('button', {
        name: it ? 'Salva playlist smart' : 'Save smart playlist'
      });
      await expect(save).toBeEnabled();
      await page.getByRole('button', { name: it ? 'Aggiungi regola' : 'Add rule' }).press('Enter');
      await page
        .getByRole('menuitem', { name: it ? 'Artista' : 'Artist', exact: true })
        .press('Enter');
      await expect(save).toBeDisabled();
      const trigger = page.getByRole('button', {
        name: it ? /Valore della regola 2/ : /Value of rule 2/
      });
      await trigger.press('Enter');
      const dialog = page.getByRole('dialog');
      const search = dialog.getByRole('searchbox');
      await expect(search).toBeFocused();
      await checkA11y(page);
      expect(await dialog.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
      for (const item of [first, second]) {
        await search.fill(item.name);
        const box = dialog.getByRole('checkbox', { name: item.name, exact: true });
        await box.press('Space');
        await expect(box).toBeChecked();
      }
      await search.fill('');
      await expect(dialog.getByRole('checkbox', { checked: true })).toHaveCount(2);
      await expect
        .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
        .toBeLessThanOrEqual(320);
      await page.keyboard.press('Escape');
      await expect(trigger).toBeFocused();
      await expect(trigger).toContainText(first.name);
      await expect(trigger).toContainText(second.name);
      await expect(save).toBeEnabled();
      await checkA11y(page);
      expect(requests.at(-1)?.[1].value).toEqual([first.id, second.id]);
      expect(
        requests
          .flat()
          .filter((rule) => rule.field === 'artist')
          .every(({ value }) => value !== null && (!Array.isArray(value) || value.length > 0))
      ).toBe(true);
      const response = page.waitForResponse(
        (r) => r.request().method() === 'POST' && r.url().endsWith('/api/playlists')
      );
      await save.click();
      const pageData = await (await response).json();
      expect(pageData.smart.rules[1].value).toEqual([first.id, second.id]);
      await expect(page).toHaveURL(/\/playlists\/\d+$/);
      const chips = page.getByRole('list', {
        name: it ? 'Regole della playlist' : 'Playlist rules'
      });
      await expect(chips).toContainText(first.name);
      await expect(chips).toContainText(second.name);
      await expect
        .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
        .toBeLessThanOrEqual(320);
    });
  });
}

test.describe('A full selection', () => {
  test.use({ locale: 'en-US' });
  test('the fiftieth choice disables only unchecked entries', async ({ page }) => {
    await newUser(page, 'smart-full');
    const choices = Array.from({ length: 51 }, (_, i) => ({
      id: 9900 + i,
      name: 'Genre ' + (i + 1)
    }));
    await page.route('**/api/genres', (route) => route.fulfill({ json: choices }));
    const rules = [{ field: 'genre', op: 'not', value: choices.slice(0, 49).map((c) => c.id) }];
    const response = await page.request.post('/api/playlists', {
      data: { name: 'Full', smart: { v: 1, match: 'all', order: 'title', rules } },
      headers: { 'sec-fetch-site': 'same-origin' }
    });
    expect(response.status()).toBe(201);
    await page.goto(`/playlists/${(await response.json()).id}/rules`);
    const value = page.getByRole('button', { name: /Value of rule 1/ });
    await expect(value).toContainText('Genre 1, Genre 2, Genre 3 and 46 more');
    await value.click();
    const box = (n: number) => page.getByRole('checkbox', { name: 'Genre ' + n, exact: true });
    await box(50).check();
    await expect(box(51)).toBeDisabled();
    await box(1).uncheck();
    await expect(box(51)).toBeEnabled();
    await box(51).check();
    await page.getByRole('button', { name: 'Done', exact: true }).click();
    await expect(value).toContainText('Genre 2, Genre 3, Genre 4 and 47 more');
  });
});
