import { checkA11y, expect, signIn, test } from './fixtures';

const api = '/api/admin/library/health';
for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    const it = locale === 'it-IT';
    test.use({ locale, viewport: { width: 320, height: 800 }, expectedErrors: [/status of 409/] });
    test('open an album, review a changed gap and acknowledge the new diagnosis', async ({
      page
    }) => {
      await signIn(page);
      const posts: unknown[] = [];
      let count = 1;
      await page.route('**' + api, (r) =>
        r.fulfill({ json: { missing: 0, unreadable: 0, copies: 0, incomplete: count } })
      );
      await page.route('**' + api + '/incomplete**', (r) => {
        if (r.request().method() === 'POST') {
          expect(new URL(r.request().url()).pathname).toBe(api + '/incomplete/9/accept');
          posts.push(r.request().postDataJSON());
          if (posts.length === 1)
            return r.fulfill({ status: 409, json: { error: { code: 'album_gaps_changed' } } });
          count = 0;
          return r.fulfill({ status: 204 });
        }
        const first = posts.length ? 4 : 2;
        const album = {
          id: 9,
          title: 'Alba',
          path: posts.length ? '' : 'Duo/Alba #1',
          signature: posts.length ? 'new' : 'old',
          gaps: [
            { disc: 1, first, last: first },
            { disc: 2, first: 5, last: 8 },
            { disc: null, first: 3, last: 3 }
          ]
        };
        return r.fulfill({ json: { items: count ? [album] : [], total: count, next: null } });
      });
      const health = page.getByRole('region', {
        name: it ? 'Salute della libreria' : 'Library health'
      });
      const report = health.getByRole('link', {
        name: it ? 'Album incompleti' : 'Incomplete albums'
      });
      await page.goto('/settings/library');
      await expect(report).toContainText('1');
      await report.press('Enter');
      await expect(health).toContainText(it ? 'tag dei file' : 'files’ tags');
      await expect(health).toContainText(it ? 'Disco 1 · Traccia 2' : 'Disc 1 · Track 2');
      await expect(health).toContainText(it ? 'Disco 2 · Tracce 5–8' : 'Disc 2 · Tracks 5–8');
      await expect(health).toContainText(it ? 'Disco 3' : 'Disc 3');
      await expect(health.getByRole('link', { name: 'Alba', exact: true })).toHaveAttribute(
        'href',
        '/albums/9'
      );
      await expect(health.getByRole('link', { name: 'Duo/Alba #1' })).toHaveAttribute(
        'href',
        '/settings/library/music/Duo/Alba%20%231'
      );
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(
        true
      );
      await checkA11y(page);
      const accept = health.getByRole('button', { name: it ? /Va bene così/ : /Fine as is/ });
      await accept.press('Enter');
      await expect(health).toContainText(it ? 'Disco 1 · Traccia 4' : 'Disc 1 · Track 4');
      await expect(
        health.getByRole('link', { name: it ? 'Cartella della musica' : 'Music folder' })
      ).toHaveAttribute('href', '/settings/library/music');
      await accept.click();
      await expect(health).toContainText(it ? 'Nessuna lacuna da verificare' : 'No gaps to review');
      expect(posts).toEqual([{ signature: 'old' }, { signature: 'new' }]);
      await page
        .getByRole('link', { name: it ? 'Gestione libreria' : 'Library management' })
        .click();
      await expect(report).toContainText('0');
    });
  });
}
