import { newUser } from './accounts';
import { checkA11y, expect, homeHeading, signIn, test } from './fixtures';

const run = {
  id: 8,
  partial: false,
  state: 'failed',
  percent: 5,
  counters: {},
  finished_at: 1_765_100_000
};
const last = { ...run, id: 9, partial: true, state: 'done', finished_at: 1_765_100_100 };
const music = { ...run, music_refusal: { reason: 'too_many_missing', known: 10, missing: 4 } };
const books = { ...run, audiobooks_refusal: { reason: 'empty', known: 3, missing: 3 } };
const trigger = (it: boolean) => (it ? 'Li ho tolti io' : 'I removed them');

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    const it = locale === 'it-IT';
    test.use({ locale, viewport: { width: 320, height: 800 } });

    for (const library of ['library', 'audiobooks']) {
      test(`${library} · cancel or confirm only the refused full scan by keyboard`, async ({
        page
      }) => {
        await signIn(page);
        const tracks = library === 'library';
        const last_full = tracks ? music : books;
        const requests: { path: string; body: unknown }[] = [];
        await page.route('**/api/library/scan', (route) => {
          expect(route.request().method()).toBe('GET');
          const running = requests.length
            ? { ...run, id: 10, state: 'running', percent: 42, finished_at: null }
            : null;
          return route.fulfill({ json: { last_full, last, running, missing_days: 17 } });
        });
        await page.route('**/api/admin/*/confirm-removal', (route) => {
          const request = route.request();
          expect(request.method()).toBe('POST');
          requests.push({ path: new URL(request.url()).pathname, body: request.postDataJSON() });
          return route.fulfill({ status: 202, json: { job_id: 10 } });
        });
        const open = page.getByRole('button', { name: trigger(it) });
        await page.goto('/settings/library');
        await expect(open).toBeVisible();
        await page.reload();
        const card = page.getByRole('region', {
          name: it ? 'Salute della libreria' : 'Library health',
          exact: true
        });
        const result = card.getByText(
          it ? /^Ultima scansione completa fermata · / : /^Last full scan stopped · /
        );
        await expect(result).toBeVisible();
        const reason = tracks
          ? it
            ? 'Musica · Manca più di un quarto dei file'
            : 'Music · More than a quarter of the files are missing'
          : it
            ? 'Audiolibri · Cartella senza file audio'
            : 'Audiobooks · No audio files in the folder';
        await expect(card.getByText(reason)).toBeVisible();
        const banner = page.getByRole('group', { name: reason });
        await expect(banner).toContainText(
          tracks
            ? it
              ? 'Brani mancanti · 4 su 10'
              : 'Missing tracks · 4 of 10'
            : it
              ? 'File di audiolibri mancanti · 3 su 3'
              : 'Missing audiobook files · 3 of 3'
        );
        await expect(open).toBeEnabled();
        await checkA11y(page);
        expect(await banner.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);

        const dialog = page.getByRole('dialog');
        const cancel = dialog.getByRole('button', { name: it ? 'Annulla' : 'Cancel' });
        await open.focus();
        for (const key of ['Escape', 'Enter']) {
          await page.keyboard.press('Enter');
          await expect(cancel).toBeFocused();
          await page.keyboard.press(key);
          await expect(dialog).toBeHidden();
          await expect(open).toBeFocused();
        }
        expect(requests).toEqual([]);

        await page.keyboard.press('Enter');
        await expect(cancel).toBeFocused();
        await expect(dialog).toContainText(
          tracks ? (it ? '4 brani' : '4 tracks') : it ? 'File mancanti · 3' : 'Missing files · 3'
        );
        await expect(dialog).toContainText(
          tracks ? (it ? '17 giorni' : '17 days') : it ? 'senza limiti di tempo' : 'at any time'
        );
        await expect(dialog).toContainText(it ? 'scansione completa' : 'full scan');
        await checkA11y(page);
        const confirm = dialog.getByRole('button', {
          name: it ? 'Conferma e scansiona' : 'Confirm and scan'
        });
        await expect(confirm).toBeInViewport({ ratio: 1 });
        await page.keyboard.press('Tab');
        await expect(confirm).toBeFocused();
        await page.keyboard.press('Enter');
        await expect(dialog).toBeHidden();
        await expect(card.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '42');
        await expect(result).toBeVisible();
        await expect(open).toBeDisabled();
        expect(requests).toEqual([
          {
            path: `/api/admin/${library}/confirm-removal`,
            body: tracks ? { job_id: 8, missing_days: 17 } : { job_id: 8 }
          }
        ]);
      });
    }
  });
}

test.describe('guard conditions', () => {
  test.use({ locale: 'it-IT' });

  test('a non-admin has no confirmation for either library and both APIs deny it', async ({
    page
  }) => {
    await newUser(page, 'guard');
    await page.route('**/api/library/scan', (route) =>
      route.fulfill({ json: { last_full: { ...music, ...books }, last, missing_days: 30 } })
    );
    const read = page.waitForResponse('**/api/library/scan');
    await page.goto('/');
    await read;
    await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
    await expect(page.getByRole('button', { name: trigger(true) })).toHaveCount(0);
    for (const library of ['library', 'audiobooks']) {
      const answer = await page.request.post(`/api/admin/${library}/confirm-removal`, {
        headers: { 'sec-fetch-site': 'same-origin' },
        data: { job_id: 8 }
      });
      expect(answer.status()).toBe(403);
    }
    await checkA11y(page);
  });

  test('an unreadable folder has no reliable count of missing files and cannot be confirmed', async ({
    page
  }) => {
    await signIn(page);
    const last_full = { ...run, music_refusal: { reason: 'missing', known: 10, missing: 0 } };
    await page.route('**/api/library/scan', (route) =>
      route.fulfill({ json: { last_full, last, missing_days: 365 } })
    );
    await page.goto('/');
    await expect(page.getByText('Brani non verificabili · 10')).toBeVisible();
    await expect(page.getByRole('button', { name: trigger(true) })).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Scansiona ora' }).first()).toBeEnabled();
  });

  test.describe('a second admin already ran another full scan', () => {
    test.use({ expectedErrors: [/status of 409/] });

    test('warns about zero recovery days, then refreshes a stale warning without a retry', async ({
      page
    }) => {
      await signIn(page);
      let posts = 0;
      await page.route('**/api/library/scan', (route) => {
        const last_full = posts ? { ...run, id: 10, state: 'done' } : music;
        return route.fulfill({ json: { last_full, last, missing_days: 0 } });
      });
      await page.route('**/api/admin/library/confirm-removal', (route) => {
        posts++;
        return route.fulfill({
          status: 409,
          json: { error: { code: 'stale_scan', message: 'stale' } }
        });
      });
      await page.goto('/');
      const open = page.getByRole('button', { name: trigger(true) });
      await open.click();
      await expect(page.getByRole('dialog')).toContainText('0 giorni');
      await page.getByRole('button', { name: 'Conferma e scansiona' }).click();
      await expect(
        page.getByText('La scansione è cambiata. Controlla di nuovo l’avviso.')
      ).toBeVisible();
      await expect(open).toBeHidden();
      expect(posts).toBe(1);
    });
  });
});
