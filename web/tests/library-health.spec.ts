import { newUser } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { emit, trackEvents } from './track-events';

const url = '/settings/library/health';
const api = '/api/admin/library/health';
const since = 1_771_523_650;
const track = (id: number, days: number) => ({
  id,
  path: `Quartetto/Alba/${id}.flac`,
  missing_since: since,
  eligible_at: since + days * 86_400
});

for (const locale of ['it-IT', 'en-US']) {
  test.describe(locale, () => {
    const it = locale === 'it-IT';
    const title = it ? 'Salute della libreria' : 'Library health';
    const missing = it ? 'Brani mancanti' : 'Missing tracks';
    const empty = it ? 'Nessun brano segnato come mancante' : 'No tracks marked as missing';
    test.use({ locale, viewport: { width: 320, height: 800 } });

    test('keyboard access, refused scan and recoverable tracks on a phone', async ({ page }) => {
      await signIn(page);
      await trackEvents(page);
      const posts: string[] = [];
      const reads: string[] = [];
      const file = 'Alba/' + 'a'.repeat(145) + '.flac';
      let total = 2;
      const last = { id: 8, partial: true, state: 'done', finished_at: since + 480 };
      const last_full = {
        id: 7,
        partial: false,
        state: 'failed',
        finished_at: since,
        music_refusal: { reason: 'missing', known: 80, missing: 0 }
      };
      page.on('request', (r) => {
        if (r.method() === 'POST' && /scan|confirm-removal/.test(r.url())) posts.push(r.url());
      });
      await page.route('**/api/library/scan', (route) =>
        route.fulfill({ json: { last_full, last, missing_days: 17 } })
      );
      await page.route('**' + api, (route) => route.fulfill({ json: { missing: total } }));
      await page.route('**' + api + '/missing**', (route) => {
        const { searchParams } = new URL(route.request().url());
        reads.push(searchParams.get('limit') ?? '');
        const items = total
          ? [
              { ...track(1, 17), path: file },
              { ...track(2, 17), path: null }
            ]
          : [];
        return route.fulfill({ json: { total, items, next: null, missing_days: 17 } });
      });

      await page.goto('/settings/library');
      const health = page.getByRole('region', { name: title });
      const link = health.getByRole('link', { name: missing });
      await expect(link).toContainText('2');
      await expect(health).toContainText(it ? 'Cartella non accessibile' : 'Folder unavailable');
      await expect(health).toContainText(it ? 'solo alcune cartelle' : 'only selected folders');
      expect(reads).toEqual([]);
      await link.focus();
      await page.keyboard.press('Enter');
      await expect(page).toHaveURL(url + '?report=missing');
      await expect(
        health.getByRole('tab', { name: it ? 'Mancanti' : 'Missing', selected: true })
      ).toBeVisible();
      await expect(health).toContainText(it ? '17 giorni' : '17 days');
      await expect(health).toContainText(it ? 'voti e ascolti' : 'ratings and plays');
      await expect(health).toContainText(it ? 'Eliminabile dal' : 'Eligible for cleanup from');
      await expect(health).toContainText(it ? 'Percorso non disponibile' : 'Path unavailable');
      await expect(health.getByText(file)).toBeVisible();
      const times = health.getByRole('listitem').first().locator('time');
      await expect(times.nth(0)).toHaveAttribute('datetime', new Date(since * 1000).toISOString());
      await expect(times.nth(1)).toHaveAttribute(
        'datetime',
        new Date(track(1, 17).eligible_at * 1000).toISOString()
      );
      expect(reads[0]).toBe('100');
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(
        true
      );
      await checkA11y(page);

      total = 0;
      await emit(page, { name: 'job.finished', data: { id: 9, kind: 'scan', state: 'done' } });
      await expect(health.getByText(empty)).toBeVisible();
      await expect(health.getByText(file)).toHaveCount(0);
      await page
        .getByRole('link', { name: it ? 'Gestione libreria' : 'Library management' })
        .press('Enter');
      await expect(page).toHaveURL('/settings/library');
      await expect(link).toContainText('0');
      expect(posts).toEqual([]);
    });
  });
}

test.describe('catalog reports', () => {
  test.use({ locale: 'en-US', expectedErrors: [/status of 400/] });

  test('retry both reads, browse the cursor chain and apply a new retention period', async ({
    page
  }) => {
    await signIn(page);
    await trackEvents(page);
    let fail = true;
    let days = 0;
    await page.route('**/api/library/scan', (route) => route.fulfill({ json: {} }));
    await page.route('**' + api + '**', (route) => {
      if (fail) return route.fulfill({ status: 400, json: { error: { code: 'bad_request' } } });
      const { pathname, searchParams } = new URL(route.request().url());
      if (pathname === api) return route.fulfill({ json: { missing: 101 } });
      const second = searchParams.get('cursor') === 'cursor-A';
      const items = second
        ? [track(101, days)]
        : Array.from({ length: 100 }, (_, i) => track(i + 1, days));
      return route.fulfill({
        json: { total: 101, items, next: second ? null : 'cursor-A', missing_days: days }
      });
    });
    const health = page.getByRole('region', { name: 'Library health' });
    const retry = health.getByRole('button', { name: 'Try again' });
    await page.goto('/settings/library');
    await expect(retry).toBeVisible();
    fail = false;
    await retry.click();
    await expect(health).toContainText('No full scan yet');
    const link = health.getByRole('link', { name: 'Missing tracks' });
    await expect(link).toContainText('101');
    fail = true;
    await link.click();
    await expect(retry).toBeVisible();
    fail = false;
    await retry.click();
    await expect(health).toContainText('0 days');
    await expect(health).toContainText('Page 1 of 2');
    await expect(health.getByRole('listitem')).toHaveCount(100);
    const next = health.getByRole('button', { name: 'Next page' });
    const previous = health.getByRole('button', { name: 'Previous page' });
    await expect(previous).toBeDisabled();
    await next.press('Enter');
    await expect(health).toContainText('Page 2 of 2');
    await expect(health.getByRole('listitem')).toHaveCount(1);
    await expect(health).toContainText(track(101, days).path);
    await expect(next).toBeDisabled();
    const times = health.locator('time');
    for (const i of [0, 1]) {
      await expect(times.nth(i)).toHaveAttribute('datetime', new Date(since * 1000).toISOString());
    }
    await checkA11y(page);
    days = 1;
    await emit(page, { name: 'settings.changed', data: { sections: ['library'] } });
    await expect(health).toContainText('at least 1 day.');
    await expect(times.nth(1)).toHaveAttribute(
      'datetime',
      new Date((since + 86_400) * 1000).toISOString()
    );
    await previous.press('Enter');
    await expect(health).toContainText('Page 1 of 2');
    await expect(health.getByRole('listitem')).toHaveCount(100);
  });

  for (const admin of [true, false]) {
    test(`no report requests by ${admin ? 'an admin without music' : 'a listener'}`, async ({
      page
    }) => {
      if (admin) {
        await signIn(page);
        const me = await (await page.request.get('/api/auth/me')).json();
        await page.route('**/api/auth/me', (route) =>
          route.fulfill({ json: { ...me, libraries: ['radio'] } })
        );
      } else await newUser(page, 'health', 'listener');

      const reads: string[] = [];
      page.on('request', (request) => {
        if (request.url().includes(api)) reads.push(request.url());
      });
      await page.goto(url);
      await expect(page).toHaveURL(admin ? '/settings/library' : '/settings/preferences');
      await expect(
        page.getByRole('heading', { name: admin ? 'Library' : 'Appearance', exact: true })
      ).toBeVisible();
      await expect(page.getByRole('region', { name: 'Library health' })).toHaveCount(0);
      expect(reads).toEqual([]);
      await checkA11y(page);
    });
  }
});

test.describe('health after a lost event stream', () => {
  test.use({ locale: 'en-US' });

  test('a missed scan invalidates old cursors even when the number missing is unchanged', async ({
    page
  }) => {
    await signIn(page);
    await trackEvents(page);
    let shifted = false;
    await page.route('**' + api + '/missing**', (r) => {
      const cursor = new URL(r.request().url()).searchParams.get('cursor');
      // After losing file 201 and recovering file 1, the old first page still has
      // 100 successors on page two, but now has a third page containing file 201.
      const first = cursor ? Number(cursor) + 1 : shifted ? 2 : 1;
      const end = shifted ? 201 : 200;
      const items = Array.from({ length: Math.min(100, end - first + 1) }, (_, i) =>
        track(first + i, 17)
      );
      return r.fulfill({
        json: {
          total: 200,
          items,
          next: first + 99 < end ? String(first + 99) : null,
          missing_days: 17
        }
      });
    });
    const connected = page.waitForResponse('**/api/events');
    await page.goto(url + '?report=missing');
    await connected;
    const health = page.getByRole('region', { name: 'Library health' });
    const next = health.getByRole('button', { name: 'Next page' });
    await next.click();
    await expect(health).toContainText('Page 2 of 2');
    await expect(next).toBeDisabled();
    shifted = true;
    const reconnected = page.waitForResponse('**/api/events');
    await emit(page, { name: 'error' });
    await reconnected;
    await expect(health).toContainText('Page 1 of 2');
    await expect(health.getByRole('listitem').first()).toContainText(track(2, 17).path);
    await next.click();
    await expect(health).toContainText('Page 2 of 2');
    await expect(health).toContainText(track(201, 17).path);
    await expect(next).toBeDisabled();
  });
});

test('the last full scan keeps its reasons after recovery and a different partial refusal', async ({
  page
}) => {
  await signIn(page);
  await trackEvents(page);
  const last_full = {
    id: 7,
    state: 'failed',
    partial: false,
    finished_at: since,
    music_refusal: { reason: 'missing', known: 80, missing: 0 },
    audiobooks_refusal: { reason: 'empty', known: 2, missing: 2 }
  };
  const last = {
    id: 9,
    state: 'failed',
    partial: true,
    finished_at: since + 120,
    music_refusal: { reason: 'too_many_missing', known: 80, missing: 24 }
  };
  let recovered = false;
  await page.route('**/api/library/scan', (route) =>
    route.fulfill({
      json: {
        last_full,
        last: recovered ? last : last_full,
        music_checked: 8,
        audiobooks_checked: 8
      }
    })
  );
  await page.goto('/settings/library');
  const health = page.getByRole('region', { name: 'Library health' });
  const full = health.getByText(/^Last full scan stopped/);
  await expect(full).toContainText('Music · Folder unavailable');
  await expect(full).toContainText('Audiobooks · No audio files in the folder');
  await expect(health.getByText(/Active warning/)).toHaveCount(0);
  recovered = true;
  await emit(page, { name: 'job.finished', data: { id: last.id, kind: 'scan', state: 'failed' } });
  await expect(
    health.getByText('Active warning · Music · More than a quarter of the files are missing')
  ).toBeVisible();
  await expect(full).toContainText('Music · Folder unavailable');
  await expect(full).toContainText('Audiobooks · No audio files in the folder');
  await checkA11y(page);
});
