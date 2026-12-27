import type { Page } from '@playwright/test';
import { mute, newUser } from './accounts';
import { devURL } from './dev';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';

// "Add to playlist" in the menus of tracks and albums, and for the tracks selected in a list,
// on the development page of the actions (tests/actions.spec.ts) against the test server.
// The track "Blu" is on the album "Blu" of the artist "Pittori" (synthlib, edge).
test.use({ baseURL: devURL });

const origin = { 'sec-fetch-site': 'same-origin' };

async function playlist(page: Page, data: Record<string, unknown>): Promise<number> {
  const made = await page.request.post('/api/playlists', { data, headers: origin });
  expect(made.status()).toBe(201);
  return ((await made.json()) as { id: number }).id;
}

async function trackIds(page: Page, id: number): Promise<number[]> {
  const answer = await page.request.get(`/api/playlists/${id}`);
  return ((await answer.json()) as { tracks: { track_id: number }[] }).tracks.map(
    (t) => t.track_id
  );
}

/** The page of the actions on "Blu" for a new user with a manual and a smart playlist. */
async function open(page: Page, browserName: string) {
  await newUser(page, `pl-menu-${browserName}`);
  await mute(page, browserName === 'firefox');
  const manual = await playlist(page, { name: 'Evening' });
  const never = { v: 1, match: 'all', rules: [{ field: 'plays', op: 'never' }], order: 'plays' };
  await playlist(page, { name: 'Never played', smart: never });
  const id = await trackId(page, 'Blu');
  await page.goto(`/dev/actions?track=${id}`);
  await expect(page.getByRole('region', { name: 'album' })).toBeVisible();
  return { id, manual };
}

test('the track menu adds the track to a playlist and takes it out', async ({
  page,
  browserName
}) => {
  const { id, manual } = await open(page, browserName);
  const region = page.getByRole('region', { name: 'track' });
  await region.getByRole('button', { name: 'More actions for Blu' }).click();
  await page.getByRole('menuitem', { name: /^Add to playlist/ }).click();
  const evening = page.getByRole('menuitemcheckbox', { name: /^Evening/ });
  await expect(evening).toHaveAttribute('aria-checked', 'false');
  await expect(evening).toBeEnabled();
  const smart = page.getByRole('menuitem', { name: /^Never played/ });
  await expect(smart).toHaveAttribute('aria-disabled', 'true');
  await expect(smart).toContainText('Smart: updates itself');
  await checkA11y(page);
  await evening.click();
  await expect(page.getByText('Added to Evening: Blu')).toBeVisible();
  expect(await trackIds(page, manual)).toEqual([id]);

  await region.getByRole('button', { name: 'More actions for Blu' }).click();
  await page.getByRole('menuitem', { name: /^Add to playlist/ }).click();
  const ticked = page.getByRole('menuitemcheckbox', { name: /^Evening/ });
  await expect(ticked).toHaveAttribute('aria-checked', 'true');
  await ticked.click();
  await expect(page.getByText('Removed from Evening: Blu')).toBeVisible();
  expect(await trackIds(page, manual)).toEqual([]);
});

test('the album menu adds the album, or makes a new playlist with it', async ({
  page,
  browserName
}) => {
  const { manual } = await open(page, browserName);
  const region = page.getByRole('region', { name: 'album' });
  await region.getByRole('button', { name: 'More actions for Blu' }).click();
  await page.getByRole('menuitem', { name: /^Add to playlist/ }).click();
  await page.getByRole('menuitem', { name: /^Evening/ }).click();
  await expect(page.getByText('Added to Evening: Blu')).toBeVisible();
  const album = await trackIds(page, manual);
  expect(album.length).toBeGreaterThan(0);

  await region.getByRole('button', { name: 'More actions for Blu' }).click();
  await page.getByRole('menuitem', { name: /^Add to playlist/ }).click();
  await page.getByRole('menuitem', { name: 'New playlist', exact: true }).click();
  await expect(
    page.getByText(new RegExp(`^Created the playlist “New playlist” with ${album.length} tracks?$`))
  ).toBeVisible();
});

test('the selection makes a playlist with its tracks, or adds them to one', async ({
  page,
  browserName
}) => {
  const { manual } = await open(page, browserName);
  const selection = page.getByRole('region', { name: 'selection' });
  await selection.getByRole('button', { name: 'Add to playlist' }).click();
  const create = page.getByRole('menuitem', { name: /^New playlist with these tracks/ });
  // A short selection reads in seconds.
  await expect(create).toContainText(/\d+ tracks? · \d+ (min|sec)/);
  await expect(page.getByText('Or add to')).toBeVisible();
  await checkA11y(page);
  await create.click();

  const dialog = page.getByRole('dialog', { name: 'New playlist' });
  const name = dialog.getByRole('textbox', { name: 'Name' });
  await expect(name).toHaveValue('The best of Pittori');
  await expect(
    dialog.getByText(/^It will hold \d+ tracks? · .+\. You can change the order later\.$/)
  ).toBeVisible();
  await checkA11y(page);
  await name.fill('Pittori live');
  await dialog.getByRole('button', { name: 'Create playlist' }).click();
  await expect(
    page.getByText(/^Created the playlist “Pittori live” with \d+ tracks?$/)
  ).toBeVisible();
  const lists = await page.request.get('/api/playlists');
  const made = ((await lists.json()) as { name: string; track_count: number }[]).find(
    (p) => p.name === 'Pittori live'
  );
  expect(made?.track_count).toBeGreaterThan(0);

  await selection.getByRole('button', { name: 'Add to playlist' }).click();
  await page.getByRole('menuitem', { name: /^Evening/ }).click();
  await expect(page.getByText(/^\d+ tracks? added to Evening$/)).toBeVisible();
  expect((await trackIds(page, manual)).length).toBe(made?.track_count);
});

test('the selection waits for the initial account response before reading playlists', async ({
  page,
  browserName
}) => {
  const started = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  let checks = 0;
  let lists = 0;
  page.on('request', (req) => {
    const { pathname } = new URL(req.url());
    if (pathname === '/api/auth/me') checks++;
    if (pathname === '/api/playlists') lists++;
  });
  await page.route('**/api/auth/me', async (route) => {
    started.resolve();
    await release.promise;
    await route.continue();
  });
  const selection = page.getByRole('region', { name: 'selection' });
  try {
    await open(page, browserName);
    await started.promise;
    await expect(selection).toBeVisible();
    expect(lists).toBe(0);
  } finally {
    release.resolve();
  }
  await selection.getByRole('button', { name: 'Add to playlist' }).click();
  await expect(page.getByRole('menuitem', { name: /^Evening/ })).toBeVisible();
  expect(checks).toBe(1);
  expect(lists).toBe(1);
});

test.describe('a failed track request', () => {
  test.use({ expectedErrors: [/status of 500/] });

  for (const [kind, title] of [
    ['album', 'Blu'],
    ['artist', 'Pittori']
  ]) {
    test(`adding an ${kind} reports the failure and lets the user retry`, async ({
      page,
      browserName
    }) => {
      const { manual } = await open(page, browserName);
      const region = page.getByRole('region', { name: kind });
      // The artist target is exercised directly in the demo. Its regular menu only queues.
      const trigger = kind === 'album' ? 'More actions for Blu' : 'Artist playlists';
      const add = async () => {
        await region.getByRole('button', { name: trigger }).click();
        await page.getByRole('menuitem', { name: /^Add to playlist/ }).click();
        await page.getByRole('menuitem', { name: /^Evening/ }).click();
      };
      await expect(region).toBeVisible();
      await page.route(`**/api/${kind}s/*`, (route) => route.fulfill({ status: 500 }), {
        times: 1
      });
      await add();
      await expect(page.getByText('The change was not saved. Try again.')).toBeVisible();
      expect(await trackIds(page, manual)).toEqual([]);
      await checkA11y(page);
      await add();
      await expect(page.getByText('Added to Evening: ' + title)).toBeVisible();
      expect((await trackIds(page, manual)).length).toBeGreaterThan(0);
    });
  }
});
