import type { Page } from '@playwright/test';
import { mute, newUser } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId, trackId } from './library';
import { catalog } from './radio';

// The Home against the test server (tests/server.sh, synthlib "edge"):
// a new user sees every part empty; a user with a synthetic history sees it filled. Each test has a
// user of its own: plays are per user.
// Within an hour of midnight UTC the browser is in Tokyo, where it is morning: a play of a minute ago counts in
// this week and in this month whenever the tests run.
const hour = new Date().getUTCHours();
test.use({ locale: 'it-IT', timezoneId: hour === 0 || hour === 23 ? 'Asia/Tokyo' : 'UTC' });

const origin = { 'sec-fetch-site': 'same-origin' };
const greeting = /^(Buongiorno|Buon pomeriggio|Buonasera), /;

type AlbumPage = { discs: { tracks: { id: number; duration_ms: number }[] }[] };

/** Records a play of `track` that started `ago` seconds ago, for the user signed in. */
async function played(page: Page, track: { id: number; duration_ms: number }, ago: number) {
  const answer = await page.request.post('/api/plays', {
    data: {
      track_id: track.id,
      played_at: Math.floor(Date.now() / 1000) - ago,
      listened_ms: track.duration_ms
    },
    headers: origin
  });
  expect(answer.status()).toBe(204);
}

test('the home page runs under the CSP and passes axe', async ({ page }) => {
  await signIn(page);
  await page.goto('/');
  // Svelte renders the heading: the start script ran.
  await expect(page.getByRole('heading', { level: 1, name: greeting })).toBeVisible();
  await checkA11y(page);
});

test('a new user sees every part of the Home empty', async ({ page, browserName }) => {
  const username = await newUser(page, `home-new-${browserName}`);
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    new RegExp(greeting.source + username)
  );
  await expect(page.getByText(/dall’ultima scansione\.$/)).toBeVisible();

  // No ratings and no plays: only "Mai ascoltati" among the mixes, so no dots.
  const featured = page.getByRole('region', { name: 'Album in evidenza' });
  await expect(featured.getByRole('heading', { name: 'Mai ascoltati' })).toBeVisible();
  await expect(featured.getByRole('button', { name: 'Riproduci Mai ascoltati' })).toBeVisible();
  await expect(featured.getByRole('group')).toHaveCount(0);
  await expect(page.getByRole('region', { name: 'Ultima radio' })).toHaveCount(0);

  const rhythm = page.getByRole('region', { name: 'Il tuo ritmo di ascolto' });
  await expect(rhythm).toContainText('Ascolta ancora un po’ per vedere il tuo ritmo.');
  await expect(
    rhythm.getByRole('img', { name: 'Mappa di calore degli ascolti per giorno e ora' })
  ).toBeVisible();
  const days = rhythm.getByRole('list', { name: 'Ascolto per giorno' }).getByRole('listitem');
  await expect(days).toHaveCount(7);
  await expect(days.first()).toHaveText('lunedì: nessun ascolto');
  const week = page.getByRole('region', { name: 'La tua settimana' });
  await expect(week).toContainText('0 min');
  await expect(week.getByText('Nessun ascolto questo mese')).toHaveCount(3);
  await expect(
    week.getByText(/^Libreria: .+ album · .+ brani · .+ ore · \d+% senza perdita$/)
  ).toBeVisible();

  const added = page.getByRole('region', { name: 'Aggiunti di recente' });
  await expect(added.getByRole('listitem')).toHaveCount(6);
  await expect(added.getByRole('link', { name: 'Vedi tutti' })).toHaveAttribute('href', '/albums');
  const playlists = page.getByRole('region', { name: 'Le tue playlist' });
  await expect(playlists.getByRole('listitem')).toHaveCount(1);
  await expect(playlists.getByRole('link', { name: /Nuova playlist/ })).toHaveAttribute(
    'href',
    '/playlists'
  );
  await checkA11y(page);

  // The cover of a recent album opens it, as its title does.
  const recent = added.getByRole('listitem').first();
  const href = await recent.getByRole('link').getAttribute('href');
  await recent.click({ position: { x: 50, y: 50 } });
  await expect(page).toHaveURL(new RegExp(`${href}$`));
});

test('a week frozen on Saturday still ends on Saturday the following Tuesday', async ({ page }) => {
  await newUser(page, 'home-frozen');
  await page.clock.setFixedTime(new Date('2026-12-15T12:00:00Z'));
  await page.route(/\/api\/me\/home\?/, async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    json.week = {
      listened_ms: 3_600_000,
      previous_ms: 0,
      change_percent: null,
      day_index: 5,
      days_ms: [600_000, 600_000, 600_000, 600_000, 600_000, 600_000, 0]
    };
    await route.fulfill({ response, json });
  });
  await page.goto('/');
  const week = page.getByRole('region', { name: 'La tua settimana' });
  await expect(week).toContainText('1 h');
  const chart = week.getByRole('img', { name: /Minuti di ascolto/ });
  await expect(chart.locator('circle')).toHaveCount(6);
  await expect(chart.locator('circle').last()).toHaveAttribute('r', '5');
  await expect(chart.locator('polyline')).toHaveAttribute('points', /^(\S+ ){5}\S+$/);
  const days = week
    .getByRole('list', { name: /Ascolto di questa settimana/ })
    .getByRole('listitem');
  await expect(days).toHaveCount(6);
  await expect(days.last()).toHaveText('sabato: 10 min');
  await checkA11y(page);
});

test('the two columns line up and stack without overflow on a phone', async ({ page }) => {
  await signIn(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/');
  const featured = page.getByRole('region', { name: 'Album in evidenza' });
  await expect(featured.getByRole('heading', { level: 3 })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  const a = (await featured.boundingBox())!;
  const b = (await page.getByRole('region', { name: 'Il tuo ritmo di ascolto' }).boundingBox())!;
  const c = (await page.getByRole('region', { name: /settimana$/i }).boundingBox())!;
  expect(a.x).toBe(b.x);
  expect(Math.round(c.x - a.x - a.width)).toBe(20);
  expect(Math.round(a.width / c.width)).toBe(2);
  expect(Math.abs(b.y + b.height - c.y - c.height)).toBeLessThanOrEqual(1);
  await checkA11y(page);
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await checkA11y(page);
});

test('the first album takes the place of an empty mix list', async ({ page }) => {
  await signIn(page);
  await albumId(page, 'Ospiti');
  const {
    items: [album]
  } = await (await page.request.get('/api/albums?limit=1')).json();
  await page.route(/\/api\/me\/mixes\?/, (route) => route.fulfill({ json: [] }));
  await page.goto('/');
  const tile = page.getByRole('region', { name: 'Album in evidenza' });
  await expect(tile.getByRole('link', { name: album.title })).toHaveAttribute(
    'href',
    '/albums/' + album.id
  );
  await expect(tile.getByRole('button', { name: 'Riproduci ' + album.title })).toBeVisible();
  await expect(tile.getByRole('group')).toHaveCount(0);
  await checkA11y(page);
});

test.describe('when the mixes fail', () => {
  test.use({ expectedErrors: [/status of 500/] });

  test('the tile says so, and "Riprova" loads them', async ({ page, browserName }) => {
    await newUser(page, `home-mixes-${browserName}`);
    await page.route(/\/api\/me\/mixes\?/, (route) => route.fulfill({ status: 500 }));
    await page.goto('/');
    const featured = page.getByRole('region', { name: 'Album in evidenza' });
    // The query retries twice before it fails; until then the tile loads, not "no mixes".
    const retry = featured.getByRole('alert').getByRole('button', { name: 'Riprova' });
    await expect(retry).toBeVisible({ timeout: 15_000 });
    await expect(featured).not.toContainText('Ancora nessun mix');
    await page.unroute(/\/api\/me\/mixes\?/);
    await retry.click();
    await expect(featured.getByRole('heading', { name: 'Mai ascoltati' })).toBeVisible();
    await checkA11y(page);
  });
});

test('a user with a history sees the Home filled', async ({ page, browserName }) => {
  await newUser(page, `home-full-${browserName}`);
  await mute(page, browserName === 'firefox');
  await catalog(page);
  const album = await albumId(page, 'Ospiti');
  const answer = await page.request.get(`/api/albums/${album}`);
  const tracks = ((await answer.json()) as AlbumPage).discs.flatMap((disc) => disc.tracks);
  expect(tracks.length).toBeGreaterThan(1);
  // Two days ago, for the artist radio of today; then the first track again, the last play.
  for (const track of tracks) await played(page, track, 2 * 86_400);
  // A full minute in one cell. The other synthetic tracks last only a few seconds.
  await played(page, { id: await trackId(page, 'Lungo'), duration_ms: 60_000 }, 120);
  await played(page, tracks[0], 60);
  // The radio of the test catalog leads nowhere, so no listen of it is recorded: the Home gets one.
  await page.route(/\/api\/me\/home\?/, async (route) => {
    const response = await route.fetch();
    const station = (await (await page.request.get('/api/radio/search?q=harbor')).json()) as {
      stations: object[];
    };
    const json = {
      ...(await response.json()),
      last_radio: { ...station.stations[0], started_at: 0 }
    };
    await route.fulfill({ response, json });
  });
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: greeting })).toBeVisible();

  const radio = page.getByRole('region', { name: 'Ultima radio' });
  await expect(radio.getByRole('link', { name: 'Harbor FM' })).toBeVisible();
  await expect(radio).toContainText('In diretta');
  await expect(radio.getByRole('button', { name: 'Ascolta Harbor FM' })).toBeVisible();
  await expect(radio).toHaveCSS('background-image', /linear-gradient/);
  for (const [width, height] of [
    [1440, 900],
    [1280, 720],
    [390, 844]
  ]) {
    await page.setViewportSize({ width, height });
    await expect(radio.locator('img')).toHaveCSS('width', '72px');
    const box = (await radio.boundingBox())!;
    const button = (await radio.getByRole('button').boundingBox())!;
    expect(button.x + button.width).toBeLessThan(box.x + box.width);
    const wide = await page.evaluate(() => document.documentElement.scrollWidth);
    expect(wide).toBeLessThanOrEqual(width);
  }
  await checkA11y(page);
  await page.setViewportSize({ width: 1280, height: 720 });

  const rhythm = page.getByRole('region', { name: 'Il tuo ritmo di ascolto' });
  await expect(rhythm).toContainText('Ascolti soprattutto');
  await expect(
    rhythm.getByRole('listitem').filter({ hasText: /di più all(e|’una)/ })
  ).not.toHaveCount(0);
  const week = page.getByRole('region', { name: 'La tua settimana' });
  await expect(week.getByRole('img', { name: /Minuti di ascolto/ })).toBeVisible();
  await expect(
    week
      .getByRole('list', { name: /Ascolto di questa settimana/ })
      .getByRole('listitem')
      .first()
  ).toHaveText(/^lunedì:/);
  await expect(week.getByRole('listitem').filter({ hasText: /Pop.*%/ })).toBeVisible();
  await expect(week.getByRole('link', { name: 'Lena Varo' })).toBeVisible();
  await expect(week.getByRole('link', { name: 'Ospiti' })).toBeVisible();
  await checkA11y(page);

  // The artist radio of Lena Varo joins "Mai ascoltati": the dots show it, and it plays.
  const featured = page.getByRole('region', { name: 'Album in evidenza' });
  await featured.getByRole('button', { name: 'Mostra Radio di Lena Varo' }).click();
  await expect(featured.getByRole('heading', { name: 'Radio di Lena Varo' })).toBeVisible();
  await featured.getByRole('button', { name: 'Riproduci Radio di Lena Varo' }).click();
  await expect(page.getByRole('button', { name: /^Apri il player/ })).toBeVisible();
  await checkA11y(page);
});

test('a deep link opens the app, which routes it', async ({ page }) => {
  // No page answers /album/42: the app's own 404 shows that index.html came and the router ran.
  await page.goto('/album/42');
  await expect(page.getByRole('heading', { level: 1, name: '404' })).toBeVisible();
  await checkA11y(page);
});

test('checkA11y fails on a serious violation', async ({ page }) => {
  await page.goto('/login');
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  // A button without a name: axe rule button-name, critical.
  await page.evaluate(() => document.body.append(document.createElement('button')));
  await expect(checkA11y(page)).rejects.toThrow(/button-name/);
});
