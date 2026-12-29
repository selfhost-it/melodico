import { checkA11y, expect, signIn, test } from './fixtures';

const api = '/api/admin/library/health/copies';
const track = (id: number) => ({
  id,
  album: id === 1 ? 'Primo' : 'Secondo',
  album_id: id === 1 ? 1 : 2,
  title: id === 1 ? 'Intro' : 'Alba',
  path: id === 1 ? 'Primo/01.flac' : 'Secondo/' + id + '.flac',
  codec: 'flac',
  container: 'flac',
  duration_ms: 187000
});

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    const it = locale === 'it-IT';
    test.use({ locale, viewport: { width: 320, height: 800 } });
    test('only fetch files when expanding a group and page through its own cursor', async ({
      page
    }) => {
      await signIn(page);
      const requests: string[] = [];
      await page.route('**' + api + '**', (r) => {
        const { pathname, searchParams } = new URL(r.request().url());
        if (pathname === api)
          return r.fulfill({
            json: { total: 1, files: 51, items: [{ id: 7, title: 'Intro', files: 51 }] }
          });
        const cursor = searchParams.get('cursor');
        requests.push([pathname, searchParams.get('limit'), cursor].join('|'));
        const items = cursor ? [track(51)] : Array.from({ length: 50 }, (_, i) => track(i + 1));
        return r.fulfill({ json: { items, total: 51, next: cursor ? null : 'more' } });
      });
      await page.goto('/settings/library/health?report=copies');
      const health = page.getByRole('region', {
        name: it ? 'Salute della libreria' : 'Library health'
      });
      await expect(health).toContainText('32 KiB');
      await expect(health).toContainText(it ? 'dischi diversi' : 'different discs');
      const group = health.getByRole('button', { name: /Intro/ });
      await expect(group).toHaveAttribute('aria-expanded', 'false');
      expect(requests).toEqual([]);
      await group.press('Enter');
      await expect(group).toHaveAttribute('aria-expanded', 'true');
      await expect(health.getByRole('link', { name: 'Primo/01.flac' })).toHaveAttribute(
        'href',
        '/settings/library/music/Primo'
      );
      await expect(health.getByRole('link', { name: 'Primo', exact: true })).toHaveAttribute(
        'href',
        '/albums/1'
      );
      await expect(health).toContainText('3:07 · FLAC');
      await expect(health).toContainText('Alba');
      expect(requests).toEqual([api + '/7|50|']);
      await health.getByRole('button', { name: it ? 'Pagina successiva' : 'Next page' }).click();
      await expect(health).toContainText('Secondo/51.flac');
      await expect(health).not.toContainText('Primo/01.flac');
      expect(requests).toEqual([api + '/7|50|', api + '/7|50|more']);
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(
        true
      );
      await checkA11y(page);
      await group.click();
      await expect(health).not.toContainText('Secondo/51.flac');
    });
  });
}
