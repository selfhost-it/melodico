import type { Page } from '@playwright/test';
import { mute, newUser, saveQueue } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';
import { catalog } from './radio';

// The Home against the test server (tests/server.sh, synthlib "edge"):
// a new user sees every part empty; a user with a synthetic history sees it filled. Each test has a
// user of its own: plays are per user.
test.use({ locale: 'it-IT' });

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
  await expect(page.getByRole('region', { name: 'Riprendi' })).toContainText(
    'Gli album che ascolti compaiono qui'
  );
  const radio = page.getByRole('region', { name: 'Ultima radio' });
  await expect(radio).toContainText('Non hai ancora ascoltato una radio.');
  await expect(radio.getByRole('link', { name: 'Esplora la radio' })).toBeVisible();

  const rhythm = page.getByRole('region', { name: 'Il tuo ritmo di ascolto' });
  await expect(rhythm).toContainText('Ancora nessun ascolto');
  await expect(
    rhythm.getByRole('img', { name: 'Mappa di calore degli ascolti per giorno e ora' })
  ).toBeVisible();
  const days = rhythm.getByRole('list', { name: 'Ascolti per giorno' }).getByRole('listitem');
  await expect(days).toHaveCount(7);
  await expect(days.first()).toHaveText('lunedì: nessun ascolto');
  const week = page.getByRole('region', { name: 'Questa settimana' });
  await expect(week).toContainText('0 min');
  await expect(week.getByText('Nessun ascolto questo mese')).toHaveCount(2);

  const added = page.getByRole('region', { name: 'Aggiunti di recente' });
  await expect(added.getByRole('listitem')).toHaveCount(5);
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
  await recent.locator('a[aria-hidden="true"]').click();
  await expect(page).toHaveURL(new RegExp(`${href}$`));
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
  await played(page, tracks[0], 60);
  // "Riprendi" goes by the saved queue: the whole album, at its first track.
  await saveQueue(
    page,
    tracks.map((track) => track.id)
  );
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

  const resume = page.getByRole('region', { name: 'Riprendi' });
  await expect(resume.getByRole('link', { name: 'Ospiti' })).toBeVisible();
  await expect(resume.getByText(/^\d+%$/)).toBeVisible();
  await expect(resume.getByText('Lena Varo', { exact: true })).toBeVisible();
  await expect(resume).toContainText(`traccia 1 di ${tracks.length}`);
  await expect(resume.getByRole('button', { name: 'Riprendi Ospiti' })).toBeVisible();
  const radio = page.getByRole('region', { name: 'Ultima radio' });
  await expect(radio.getByRole('link', { name: 'Harbor FM' })).toBeVisible();
  await expect(radio).toContainText('In diretta');
  await expect(radio.getByRole('button', { name: 'Ascolta Harbor FM' })).toBeVisible();
  // The blue glow of the design (#0B3954): an invalid background would leave the tile transparent.
  await expect(radio).toHaveCSS('background-image', /rgb\(11, 57, 84\)/);

  // The cover and the logo are as large as each other, smaller in a tile under 400 px.
  const pictures = [resume.locator('.cover'), radio.locator('.art img')];
  for (const [width, height, side] of [
    [1440, 900, 132],
    [1280, 720, 96],
    [390, 844, 96]
  ]) {
    await page.setViewportSize({ width, height });
    for (const picture of pictures) {
      await expect(picture).toHaveCSS('width', `${side}px`);
      await expect(picture).toHaveCSS('height', `${side}px`);
    }
    for (const tile of [resume, radio]) {
      const box = (await tile.boundingBox())!;
      const button = (await tile.getByRole('button').boundingBox())!;
      expect(button.x + button.width).toBeLessThan(box.x + box.width);
      expect(button.y + button.height).toBeLessThan(box.y + box.height);
    }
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
  const week = page.getByRole('region', { name: 'Questa settimana' });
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
