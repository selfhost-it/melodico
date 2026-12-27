import type { Page } from '@playwright/test';
import { mute, newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';
import { PAGE, track } from './track-pages';

// The Tracks page against the test server (tests/server.sh), with a user of
// its own in each test: columns, favorites and disabled tracks are per user. The track "Blu" is on the
// album "Blu" of the artist "Pittori" (synthlib, edge).
// The albums of the edge library have no cover: GET /api/images/album/{id} answers 404.
test.use({ expectedErrors: [/status of 404/] });

/** The Tracks page, signed in as a new user with `role`. */
async function open(
  page: Page,
  browserName: string,
  prefix: string,
  role: 'user' | 'listener' = 'user'
) {
  await newUser(page, `tracks-${prefix}-${browserName}`, role);
  await mute(page, browserName === 'firefox');
  // The rights of the user decide what shows: wait for them, so a missing control is not a slow one.
  const me = page.waitForResponse((r) => r.url().endsWith('/api/auth/me'));
  await page.goto('/tracks');
  await me;
  await expect(page.getByRole('heading', { level: 1, name: 'Tracks' })).toBeVisible();
  const table = page.getByRole('table', { name: 'Tracks' });
  await expect(table.getByRole('row').nth(1)).toBeVisible();
  return table;
}

test('the page lists the tracks of the library and passes axe', async ({ page, browserName }) => {
  const table = await open(page, browserName, 'list');
  const { total } = (await (await page.request.get('/api/tracks?limit=1')).json()) as {
    total: number;
  };
  await expect(table).toHaveAttribute('aria-rowcount', String(total + 1));
  await expect(page.getByText(`Showing ${total} of ${total} tracks`)).toBeVisible();
  // The default columns of the Tracks page.
  for (const name of ['title', 'artist', 'album', 'your rating', 'plays', 'duration', 'quality']) {
    await expect(
      table.getByRole('button', { name: new RegExp(`^Sort by ${name},`) })
    ).toBeVisible();
  }
  await expect(table.getByRole('button', { name: /^Sort by year,/ })).toHaveCount(0);
  await checkA11y(page);
});

test('the chosen columns stay after a reload', async ({ page, browserName }) => {
  const table = await open(page, browserName, 'columns');
  await page.getByRole('button', { name: 'Choose columns' }).click();
  const menu = page.getByRole('menu', { name: 'Choose columns' });
  await expect(menu.getByRole('menuitemcheckbox', { name: 'Album' })).toBeChecked();
  await menu.getByRole('menuitemcheckbox', { name: 'Album' }).click();
  await menu.getByRole('menuitemcheckbox', { name: 'Year' }).click();
  // The menu stays open while the user picks.
  await expect(menu.getByRole('menuitemcheckbox', { name: 'Year' })).toBeChecked();
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(table.getByRole('button', { name: /^Sort by year,/ })).toBeVisible();
  await page.reload();
  await expect(table.getByRole('button', { name: /^Sort by year,/ })).toBeVisible();
  await expect(table.getByRole('button', { name: /^Sort by album,/ })).toHaveCount(0);
  await page.getByRole('button', { name: 'Choose columns' }).click();
  await menu.getByRole('menuitem', { name: 'Restore defaults' }).click();
  await expect(table.getByRole('button', { name: /^Sort by album,/ })).toBeVisible();
  await expect(table.getByRole('button', { name: /^Sort by year,/ })).toHaveCount(0);
});

test('a click on a header sorts the table both ways', async ({ page, browserName }) => {
  const table = await open(page, browserName, 'sort');
  // By artist at first; the button says what a click does.
  const title = table.getByRole('columnheader').nth(2);
  await expect(title).toHaveAttribute('aria-sort', 'ascending');
  const first = async (order: string) => {
    const answer = await page.request.get(`/api/tracks?sort=title&order=${order}&limit=1`);
    return ((await answer.json()) as { items: { title: string }[] }).items[0].title;
  };
  await table.getByRole('button', { name: 'Sort by title, A to Z' }).click();
  await expect(table.getByRole('button', { name: 'Sort by title, Z to A' })).toBeVisible();
  await expect(title).toHaveAttribute('aria-sort', 'ascending');
  await expect(table.getByRole('row').nth(1)).toContainText(await first('asc'));
  await table.getByRole('button', { name: 'Sort by title, Z to A' }).click();
  await expect(title).toHaveAttribute('aria-sort', 'descending');
  await expect(table.getByRole('row').nth(1)).toContainText(await first('desc'));
  const plays = table.getByRole('button', { name: 'Sort by plays, descending' });
  await plays.click();
  await expect(title).not.toHaveAttribute('aria-sort');
  await expect(table.getByRole('columnheader', { name: /^Sort by plays/ })).toHaveAttribute(
    'aria-sort',
    'descending'
  );
});

test('the filters narrow the list, and none left shows the empty state', async ({
  page,
  browserName
}) => {
  await open(page, browserName, 'filters');
  const status = page.getByRole('group', { name: 'Filter by status' });
  await status.getByRole('button', { name: /^Disabled/ }).click();
  await expect(status.getByRole('button', { name: /^Disabled/ })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(page.getByText('No tracks match these filters.')).toBeVisible();
  await checkA11y(page);
});

test('the row menu disables a track, which shows greyed out', async ({ page, browserName }) => {
  const table = await open(page, browserName, 'menu');
  // "Blu" alone in the list: a favorite, and the Favorites filter.
  const id = await trackId(page, 'Blu');
  const origin = { 'sec-fetch-site': 'same-origin' };
  expect((await page.request.put(`/api/favorites/track/${id}`, { headers: origin })).ok()).toBe(
    true
  );
  const status = page.getByRole('group', { name: 'Filter by status' });
  await status.getByRole('button', { name: /^Favorites/ }).click();
  await expect(table).toHaveAttribute('aria-rowcount', '2');
  await table.getByRole('button', { name: 'More actions for Blu' }).click();
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem', { name: /^Go to album/ })).toBeVisible();
  await menu.getByRole('menuitem', { name: /^Disable track/ }).click();
  const row = table.getByRole('row').nth(1);
  await expect(row.getByText('Disabled', { exact: true })).toBeVisible();
  await expect(row.getByRole('button', { name: 'Blu: track disabled' })).toBeAttached();
  await expect(status.getByRole('button', { name: /^Disabled/ })).toContainText('1');
  await checkA11y(page);
});

test('a right click or Shift+F10 on a row opens its menu', async ({ page, browserName }) => {
  const table = await open(page, browserName, 'context');
  const row = table.getByRole('row').nth(1);
  const title = (await row
    .getByRole('button', { name: /^Play / })
    .getAttribute('aria-label'))!.replace(/^Play /, '');
  // The plays cell: no link or button in it.
  await row.getByRole('cell').nth(5).click({ button: 'right' });
  const menu = page.getByRole('menu', { name: `Actions for ${title}` });
  await expect(menu.getByRole('menuitem', { name: /^Go to album/ })).toBeVisible();
  await expect(menu.getByRole('menuitem', { name: /^Disable track/ })).toBeVisible();
  await checkA11y(page);
  await menu.getByRole('menuitem', { name: 'Add to queue' }).click();
  await expect(page.getByText(`Added to the queue: ${title}`)).toBeVisible();
  // From the keyboard, on anything inside the row.
  await row.getByRole('button', { name: `Play ${title}` }).focus();
  await page.keyboard.press('Shift+F10');
  await expect(menu).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  // The header has no menu of the app.
  await table.getByRole('columnheader').nth(5).click({ button: 'right' });
  await expect(page.getByRole('menu')).toHaveCount(0);
});

test('a listener sees no rating, favorite or "Disable"', async ({ page, browserName }) => {
  const table = await open(page, browserName, 'listener', 'listener');
  await expect(table.getByRole('button', { name: /^Sort by plays,/ })).toBeVisible();
  await expect(table.getByRole('button', { name: /^Sort by your rating,/ })).toHaveCount(0);
  const status = page.getByRole('group', { name: 'Filter by status' });
  await expect(status.getByRole('button', { name: /^Never played/ })).toBeVisible();
  await expect(status.getByRole('button', { name: /^(Favorites|Rated)/ })).toHaveCount(0);
  // Neither the chip nor the count of the head.
  await expect(page.getByText('Favorites', { exact: true })).toHaveCount(0);
  await page.getByRole('button', { name: 'Choose columns' }).click();
  const menu = page.getByRole('menu', { name: 'Choose columns' });
  await expect(menu.getByRole('menuitemcheckbox', { name: 'Plays' })).toBeVisible();
  await expect(menu.getByRole('menuitemcheckbox', { name: 'Your rating' })).toHaveCount(0);
  await page.keyboard.press('Escape');
  // The selection bar queues the tracks, and disables none.
  await table.getByRole('row').nth(1).getByRole('checkbox').click();
  const bar = page.getByRole('group', { name: 'Actions on the selected tracks' });
  await expect(bar.getByRole('button', { name: 'Add to queue' })).toBeVisible();
  await expect(bar.getByRole('button', { name: 'Disable' })).toHaveCount(0);
  await checkA11y(page);
});

test('an active Tracks filter opens a smart draft and cancel restores the selection', async ({
  page,
  browserName
}) => {
  const table = await open(page, browserName, 'draft');
  const openDraft = page.getByRole('button', { name: 'Save as smart playlist' });
  await expect(openDraft).toHaveCount(0);
  const creations: string[] = [];
  page.on('request', (request) => {
    if (request.method() === 'POST' && request.url().endsWith('/api/playlists'))
      creations.push(request.url());
  });
  await table.getByRole('button', { name: /^Sort by album,/ }).click();
  await expect(openDraft).toHaveCount(0);
  const status = page.getByRole('group', { name: 'Filter by status' });
  await status.getByRole('button', { name: /^Never played/ }).press('Space');
  await expect(openDraft).toBeVisible();
  const decade = Math.floor(new Date().getFullYear() / 10) * 10;
  await page.getByRole('combobox', { name: /^Year/ }).click();
  await page.getByRole('option', { name: `${decade}–${decade + 9}` }).click();
  await page.getByRole('combobox', { name: /^Quality/ }).click();
  await page.getByRole('option', { name: 'Lossless', exact: true }).click();
  const search = `?status=unplayed&decade=${decade}&quality=lossless&sort=album`;
  await expect(page).toHaveURL('/tracks' + search);
  await page.reload();
  await expect(openDraft).toBeEnabled();
  await checkA11y(page);
  const preview = page.waitForResponse((r) => new URL(r.url()).pathname === '/api/smart/preview');
  await openDraft.press('Enter');
  const answer = await preview;
  expect(answer.status()).toBe(200);
  expect(answer.request().postDataJSON()).toEqual({
    v: 1,
    match: 'all',
    order: 'artist_album',
    limit: null,
    rules: [
      { field: 'plays', op: 'never', value: null },
      { field: 'year', op: 'gte', value: decade },
      { field: 'quality', op: 'not', value: 'lossy' }
    ]
  });
  await expect(page).toHaveURL('/playlists/new-smart' + search);
  const note = page.getByText(/Disabled tracks are always left out/);
  await expect(note).toContainText('Lossless includes Hi-Res');
  await expect(note).toContainText(`from ${decade}`);
  await expect(note).toContainText('The Tracks sort is unavailable');
  await expect(page.getByRole('button', { name: 'Save smart playlist' })).toBeEnabled();
  await checkA11y(page);
  await page.getByRole('button', { name: 'Cancel' }).press('Enter');
  await expect(page).toHaveURL('/tracks' + search);
  await expect(status.getByRole('button', { name: /^Never played/ })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(page.getByRole('combobox', { name: /^Year/ })).toContainText(String(decade));
  await expect(page.getByRole('combobox', { name: /^Quality/ })).toContainText('Lossless');
  await expect(page.getByRole('columnheader', { name: /^Sort by album,/ })).toHaveAttribute(
    'aria-sort',
    'ascending'
  );
  expect(creations).toEqual([]);
});

test('disabled tracks and invalid draft addresses explain why saving is unavailable', async ({
  page,
  browserName
}) => {
  await open(page, browserName, 'blocked');
  await page
    .getByRole('group', { name: 'Filter by status' })
    .getByRole('button', { name: /^Disabled/ })
    .click();
  const button = page.getByRole('button', { name: 'Save as smart playlist' });
  await expect(button).toBeDisabled();
  await expect(button).toHaveAccessibleDescription(/exclude disabled tracks/);
  await checkA11y(page);
  await page.goto('/playlists/new-smart?status=disabled&genre=1');
  await expect(page.getByText(/Smart playlists exclude disabled tracks/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Save smart playlist' })).toHaveCount(0);
  await page.goto('/playlists/new-smart?status=favorites&decade=1940');
  await expect(page.getByText(/Check the filters and sort order/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Save smart playlist' })).toHaveCount(0);
  await checkA11y(page);
});

test('a listener cannot create a smart playlist from Tracks or a direct address', async ({
  page,
  browserName
}) => {
  await open(page, browserName, 'draft-ro', 'listener');
  await page
    .getByRole('group', { name: 'Filter by status' })
    .getByRole('button', { name: /^Never played/ })
    .click();
  await expect(page).toHaveURL('/tracks?status=unplayed');
  await expect(page.getByRole('button', { name: 'Save as smart playlist' })).toHaveCount(0);
  for (const query of ['?status=unplayed', '']) {
    await page.goto('/playlists/new-smart' + query);
    await expect(
      page.getByText('With the Listen only role you cannot change anything.')
    ).toBeVisible();
    await expect(page.getByRole('button', { name: 'Save smart playlist' })).toHaveCount(0);
  }
  await checkA11y(page);
});

test('opening a draft leaves the next Tracks cursor untouched', async ({ page }) => {
  await newUser(page, 'draft-pages');
  await trackId(page, 'Blu');
  const pages: (string | null)[] = [];
  await page.route('**/api/images/**', (route) => route.fulfill({ status: 204 }));
  await page.route(
    (url) => url.pathname === '/api/tracks',
    (route) => {
      const params = new URL(route.request().url()).searchParams;
      pages.push(params.get('cursor'));
      const items = Array.from({ length: PAGE }, (_, i) => ({
        ...track(i),
        plays: 0,
        last_played_at: null,
        disabled: false
      }));
      return route.fulfill({
        json: { items, next: params.has('cursor') ? null : 'second', total: PAGE * 2 }
      });
    }
  );
  await page.goto('/tracks?status=unplayed');
  await expect(page.getByRole('table', { name: 'Tracks' })).toHaveAttribute(
    'aria-rowcount',
    String(PAGE + 1)
  );
  const preview = page.waitForRequest((r) => new URL(r.url()).pathname === '/api/smart/preview');
  await page.getByRole('button', { name: 'Save as smart playlist' }).click();
  expect((await preview).postDataJSON()).toEqual({
    v: 1,
    match: 'all',
    order: 'artist_album',
    limit: null,
    rules: [{ field: 'plays', op: 'never', value: null }]
  });
  await expect(page.getByRole('button', { name: 'Save smart playlist' })).toBeEnabled();
  expect(pages).toEqual([null]);
});
