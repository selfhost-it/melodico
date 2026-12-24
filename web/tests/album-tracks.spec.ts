import type { Page } from '@playwright/test';
import { mute, newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { albumId } from './library';

// "Brani" of the album page against the test server (tests/server.sh). "Due
// rive" has two discs of two tracks, "Ospiti" has guests (synthlib, edge). Each test has a user of its
// own; an album without a cover answers 404 to the head of its menu, and the browser reports it.
test.use({ expectedErrors: [/status of 404/] });

async function open(page: Page, browserName: string, title: string, role: 'user' | 'listener') {
  await newUser(page, `album-tracks-${role}-${browserName}`, role);
  await mute(page, browserName === 'firefox');
  await page.goto(`/albums/${await albumId(page, title)}`);
  await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();
  return page.getByRole('region', { name: 'Tracks' });
}

/** The titles of the rows, in the order shown. */
const titles = (page: Page) =>
  page.getByRole('region', { name: 'Tracks' }).locator('li .name .text');
const row = (page: Page, title: string) =>
  page.getByRole('listitem').filter({ has: page.getByText(title, { exact: true }) });
/** The numbers in "#", in the order shown. */
const numbers = (page: Page) => page.getByRole('region', { name: 'Tracks' }).locator('li .number');

test('tracks by disc: rating, filter, sorts, play and disable', async ({ page, browserName }) => {
  const tracks = await open(page, browserName, 'Due rive', 'user');
  await expect(tracks.getByRole('heading', { level: 3 })).toHaveText(['Disc 1', 'Disc 2']);
  await expect(titles(page)).toHaveText(['Sponda', 'Guado', 'Riva', 'Foce']);
  await expect(numbers(page)).toHaveText(['1', '2', '1', '2']);
  await checkA11y(page);

  // "Il tuo voto" from the keyboard: Enter on the fourth star of "Guado".
  await tracks
    .getByRole('group', { name: 'Rating of Guado' })
    .getByRole('button', { name: '4 stars' })
    .focus();
  await page.keyboard.press('Enter');
  await expect(
    tracks.getByRole('group', { name: 'Rating of Guado' }).getByRole('button', { name: '4 stars' })
  ).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByText('1 of 4 tracks rated')).toBeVisible();

  // "Solo da 4 stelle in su" keeps "Guado" under its disc.
  const filter = page.getByRole('button', { name: 'Only 4 stars and up' });
  await filter.click();
  await expect(filter).toHaveAttribute('aria-pressed', 'true');
  await expect(titles(page)).toHaveText(['Guado']);
  await expect(tracks.getByRole('heading', { level: 3 })).toHaveText(['Disc 1']);
  await filter.click();
  await expect(titles(page)).toHaveCount(4);

  // By title, both ways, in one list; the chip goes back to the album order.
  await tracks.getByRole('button', { name: 'Sort by title, A to Z' }).click();
  await expect(titles(page)).toHaveText(['Foce', 'Guado', 'Riva', 'Sponda']);
  // Each track keeps its own number on its disc, whatever the sort.
  await expect(numbers(page)).toHaveText(['2', '2', '1', '1']);
  await expect(tracks.getByRole('heading', { level: 3 })).toHaveCount(0);
  await tracks.getByRole('button', { name: 'Sort by title, Z to A' }).click();
  await expect(titles(page)).toHaveText(['Sponda', 'Riva', 'Guado', 'Foce']);
  await tracks.getByRole('button', { name: /^By title · Z–A/ }).click();
  await expect(titles(page)).toHaveText(['Sponda', 'Guado', 'Riva', 'Foce']);

  // A row plays the list as shown, from that track.
  const saved = page.waitForRequest(
    (r) => r.url().endsWith('/api/me/queue') && r.method() === 'PUT'
  );
  await tracks.getByRole('button', { name: 'Play Riva' }).click();
  const queue = (await saved).postDataJSON() as { track_ids: number[]; current_index: number };
  expect(queue.track_ids).toHaveLength(4);
  expect(queue.current_index).toBe(2);

  // Disabled: dimmed, with its badge, and it does not play; then enabled again.
  await tracks.getByRole('button', { name: 'More actions for Foce' }).click();
  await page.getByRole('menuitem', { name: /^Disable/ }).click();
  await expect(page.getByText('Disabled: Foce. It won’t be played.')).toBeVisible();
  await expect(row(page, 'Foce').getByText('Disabled', { exact: true })).toBeVisible();
  await expect(tracks.getByRole('button', { name: 'Foce: track disabled' })).toHaveAttribute(
    'aria-disabled',
    'true'
  );
  await tracks.getByRole('button', { name: 'More actions for Foce' }).click();
  await page.getByRole('menuitem', { name: /^Enable track/ }).click();
  await expect(page.getByText('Enabled again: Foce')).toBeVisible();
  await expect(tracks.getByRole('button', { name: 'Play Foce' })).toBeVisible();
});

test('columns of every track list, and the sorts by last play', async ({ page, browserName }) => {
  const tracks = await open(page, browserName, 'Due rive', 'user');
  // Guado played last, Riva before it; Sponda and Foce never.
  const id = await albumId(page, 'Due rive');
  const album = (await (await page.request.get(`/api/albums/${id}`)).json()) as {
    discs: { tracks: { id: number; title: string }[] }[];
  };
  const ids = new Map(album.discs.flatMap((d) => d.tracks).map((t) => [t.title, t.id]));
  const now = Math.floor(Date.now() / 1000);
  for (const [title, ago] of [
    ['Riva', 600],
    ['Guado', 60]
  ] as const) {
    const answer = await page.request.post('/api/plays', {
      data: { track_id: ids.get(title), played_at: now - ago, listened_ms: 1000 },
      headers: { 'sec-fetch-site': 'same-origin' }
    });
    expect(answer.status()).toBe(204);
  }
  await page.reload();
  await expect(titles(page)).toHaveCount(4);

  // "Ultimo ascolto" is hidden until the user picks it; the choice is saved for every track list.
  const last = tracks.getByRole('button', { name: 'Sort by last played, most recent first' });
  await expect(last).toHaveCount(0);
  await tracks.getByRole('button', { name: 'Choose columns' }).click();
  const menu = page.getByRole('menu', { name: 'Table columns' });
  await expect(menu.getByRole('menuitemcheckbox')).toHaveText([
    'Your rating',
    'Plays',
    'Last played',
    'Duration',
    'Quality'
  ]);
  const lastPlayed = menu.getByRole('menuitemcheckbox', { name: 'Last played' });
  await expect(lastPlayed).toHaveAttribute('aria-checked', 'false');
  await checkA11y(page);
  const saved = page.waitForResponse(
    (r) => r.url().endsWith('/api/me/prefs') && r.request().method() === 'PUT'
  );
  await lastPlayed.click();
  await expect(lastPlayed).toHaveAttribute('aria-checked', 'true');
  const body = (await saved).request().postDataJSON() as { tracks_columns: string[] };
  expect(body.tracks_columns).toContain('last_played');
  await page.keyboard.press('Escape');
  await page.reload();
  await expect(last).toBeVisible();
  await expect(row(page, 'Sponda').getByText('Never')).toBeVisible();

  // By last play, both ways: never played is the furthest, a tie keeps the album order.
  await last.click();
  await expect(titles(page)).toHaveText(['Guado', 'Riva', 'Sponda', 'Foce']);
  await expect(tracks.getByRole('button', { name: /^By last played · most recent/ })).toBeVisible();
  await tracks.getByRole('button', { name: 'Sort by last played, least recent first' }).click();
  await expect(titles(page)).toHaveText(['Sponda', 'Foce', 'Riva', 'Guado']);
  await tracks.getByRole('button', { name: /^By last played · least recent/ }).click();
  await expect(titles(page)).toHaveText(['Sponda', 'Guado', 'Riva', 'Foce']);

  // "Ripristina predefinite" hides it again.
  await tracks.getByRole('button', { name: 'Choose columns' }).click();
  await page.getByRole('menuitem', { name: 'Restore defaults' }).click();
  await expect(last).toHaveCount(0);
});

test('another album opens unfiltered, with the focus on its title', async ({
  page,
  browserName
}) => {
  await open(page, browserName, 'Due rive', 'user');
  const filter = page.getByRole('button', { name: 'Only 4 stars and up' });
  await filter.click();
  await expect(filter).toHaveAttribute('aria-pressed', 'true');
  // A link to another album, followed in the app as from the search palette or the player.
  const other = await albumId(page, 'Ospiti');
  await page.evaluate((href) => {
    const link = document.createElement('a');
    link.href = href;
    document.querySelector('main')!.append(link);
    link.click();
  }, `/albums/${other}`);
  await expect(page).toHaveURL(new RegExp(`/albums/${other}$`));
  await expect(page.getByRole('heading', { level: 1, name: 'Ospiti' })).toBeFocused();
  await expect(filter).toHaveAttribute('aria-pressed', 'false');
  await expect(page.getByText('No track with 4 stars or more.')).toHaveCount(0);
});

test('every track names its own artist, in a compilation too', async ({ page, browserName }) => {
  await open(page, browserName, 'Inverno', 'user');
  for (const [title, artist] of [
    ['Neve', 'Lena Varo'],
    ['Gelo', 'Lena Varo'],
    ['Brina', 'Miro Sol'],
    ['Vento', 'Ada Neri']
  ])
    await expect(row(page, title).getByRole('link')).toHaveText(artist);
  await checkA11y(page);
  await row(page, 'Brina').getByRole('link').click();
  await expect(page.getByRole('heading', { level: 1, name: 'Miro Sol' })).toBeVisible();
});

test('resizing keeps the row action focused and shows one rating per track', async ({
  page,
  browserName
}) => {
  const section = await open(page, browserName, 'Due rive', 'user');
  const menu = section.getByRole('button', { name: 'More actions for Guado' });
  await menu.focus();
  for (const width of [1440, 390, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    const narrow = width === 390;
    await expect(section.locator('li .title .rating')).toHaveCount(narrow ? 4 : 0);
    await expect(section.locator('li .quality')).toHaveCount(narrow ? 0 : 4);
    await expect(section.getByRole('group', { name: /^Rating of/ })).toHaveCount(4);
    await expect(menu).toBeFocused();
    await expect(section.getByRole('button', { name: /^More actions for/ })).toHaveCount(4);
  }
  await menu.press('Enter');
  await expect(page.getByRole('menu')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(menu).toBeFocused();
  await checkA11y(page);
});

test('focused star survives stacking and moving back to the rating column', async ({
  page,
  browserName
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  const section = await open(page, browserName, 'Due rive', 'user');
  const group = section.getByRole('group', { name: 'Rating of Guado' });
  const star = group.getByRole('button', { name: '4 stars' });
  await star.focus();
  for (const width of [390, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    await expect(section.locator('li .title .rating')).toHaveCount(width === 390 ? 4 : 0);
    await expect(star).toBeFocused();
    await expect(group.getByRole('button')).toHaveCount(5);
  }
  await page.keyboard.press('Space');
  await expect(star).toHaveAttribute('aria-pressed', 'true');
  await checkA11y(page);
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('the artists sit between the title and the stars, cut short if long', async ({
    page,
    browserName
  }) => {
    await open(page, browserName, 'Ospiti', 'user');
    const coro = row(page, 'Coro');
    const artists = coro.getByRole('link', { name: 'Lena Varo with Miro Sol, Ada Neri' });
    await expect(artists).toHaveCSS('text-overflow', 'ellipsis');
    const title = (await coro.locator('.name').boundingBox())!;
    const line = (await artists.boundingBox())!;
    const stars = (await coro.getByRole('group', { name: 'Rating of Coro' }).boundingBox())!;
    const actions = (await coro.locator('.actions').boundingBox())!;
    expect(line.y).toBeGreaterThanOrEqual(title.y + title.height - 1);
    expect(stars.y).toBeGreaterThanOrEqual(line.y + line.height - 1);
    expect(line.x + line.width).toBeLessThanOrEqual(actions.x);
    await checkA11y(page);
  });
});

test('a listener sees the artists and guests, and no rating or filter', async ({
  page,
  browserName
}) => {
  const tracks = await open(page, browserName, 'Ospiti', 'listener');
  await expect(row(page, 'Uno').getByRole('link')).toHaveText('Lena Varo with Miro Sol');
  await expect(tracks.getByRole('group', { name: /^Rating of/ })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Only 4 stars and up' })).toHaveCount(0);
  await expect(tracks.getByText('Your rating')).toHaveCount(0);
  await checkA11y(page);
});
