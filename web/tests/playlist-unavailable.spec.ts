import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';

for (const language of ['it-IT', 'en-US']) {
  test.describe(language, () => {
    const it = language === 'it-IT';
    test.use({
      locale: language,
      viewport: it ? { width: 390, height: 844 } : { width: 1280, height: 900 }
    });

    test('a missing duplicate opens at its own position from a second page', async ({ page }) => {
      await newUser(page, 'lost-song');
      const headers = { 'sec-fetch-site': 'same-origin' };
      const list = '/api/playlists';
      const made = await page.request.post(list, { headers, data: { name: 'Road trip' } });
      const { id } = await made.json();
      const path = list + '/' + id;
      const song = await trackId(page, 'Lungo');
      const added = await page.request.post(path + '/tracks', {
        headers,
        data: { tracks: Array(51).fill(song) }
      });
      expect(added.ok()).toBe(true);
      const full = await (await page.request.get(path)).json();
      full.unavailable_count = 51;
      for (const row of full.tracks) {
        row.track = null;
        row.unavailable = {
          title: row.position === 1 ? null : 'Lungo',
          artist: row.position === 1 ? null : 'Synth',
          removed: row.position > 0
        };
      }
      const pages: string[] = [];
      // The client may refetch during teardown. Prepare the fixture while the request
      // context is still open, before installing the route.
      const summaries = await (await page.request.get(list)).json();
      summaries.find((p: { id: number }) => p.id === id).unavailable_count = 51;
      await page.route('**' + list, (route) => route.fulfill({ json: summaries }));
      await page.route('**' + path + '?**', (route) => route.fulfill({ json: full }));
      await page.route('**' + path + '/unavailable?**', (route) => {
        const query = new URL(route.request().url()).searchParams;
        const start = Number(query.get('offset'));
        pages.push(start + ':' + query.get('limit'));
        return route.fulfill({ json: full.tracks.slice(start, start + 50) });
      });
      await page.goto('/playlists');
      const issue = page.getByRole('link', {
        name: it ? '51 posizioni non disponibili' : '51 unavailable positions'
      });
      await expect(issue).toBeVisible();
      expect(pages).toEqual([]);
      await issue.press('Enter');
      await expect(page.getByText(it ? 'Nome non disponibile' : 'Name unavailable')).toBeVisible();
      await expect(
        page.getByText(it ? 'Assente · può tornare' : 'Temporarily missing · may return')
      ).toBeVisible();
      expect(pages).toEqual(['0:50']);
      await checkA11y(page);
      await page.getByRole('link', { name: it ? 'Pagina successiva' : 'Next page' }).press('Enter');
      const entry = page.getByRole('link', { name: /51 Lungo Synth/ });
      await expect(entry).toBeVisible();
      expect(pages.at(-1)).toBe('50:50');
      await entry.press('Enter');
      const row = page.locator('[data-index="50"]');
      await expect(row).toBeFocused();
      await expect(row).toBeInViewport();
      await expect(row).toContainText(it ? 'Eliminato dalla libreria' : 'Removed from the library');
      await checkA11y(page);
    });
  });
}
