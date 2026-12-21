import type { Locator, Page } from '@playwright/test';
import { listener, newUser, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { albumId, trackId } from './library';
import { longLibrary } from './long-lists';

// The player island in the top bar of every page, against the test server (tests/server.sh):
// compact and full, paused and playing, from the keyboard, with axe in each state. Each test has a user
// of its own, so the browsers that run in parallel do not share a queue.
test.use({ locale: 'it-IT' });

const opener = (page: Page, title = 'Lungo') =>
  page.getByRole('button', { name: `Apri il player: ${title}` });
const panel = (page: Page) => page.getByRole('region', { name: 'Player' });

test('the island hides with an empty queue; compact, it plays and pauses', async ({
  page,
  browserName
}) => {
  const ids = await listener(page, `island-${browserName}`, browserName);
  await page.goto('/albums');
  await expect(page.getByRole('heading', { level: 1, name: 'Album' })).toBeVisible();
  await expect(page.getByRole('button', { name: /^Apri il player/ })).toHaveCount(0);
  await checkA11y(page);

  await saveQueue(page, ids);
  await page.reload();
  await expect(opener(page)).toHaveAttribute('aria-expanded', 'false');
  const top = page.getByRole('banner');
  const record = top.locator('.vinyl');
  await expect(record).toHaveCSS('animation-play-state', 'paused');
  await checkA11y(page);

  await top.getByRole('button', { name: 'Riproduci', exact: true }).click();
  await expect(top.getByRole('button', { name: 'Pausa', exact: true })).toBeVisible();
  await expect(record).toHaveCSS('animation-play-state', 'running');
  await checkA11y(page);
  const width = () => top.locator('.fill span').evaluate((el) => el.getBoundingClientRect().width);
  const first = await width();
  await expect.poll(width).toBeGreaterThan(first);
  await expect(panel(page)).toHaveCount(0);
  // "Riduci movimento": the record stands still.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(record).toHaveCSS('animation-name', 'none');
  await top.getByRole('button', { name: 'Pausa', exact: true }).click();
  await expect(top.getByRole('button', { name: 'Riproduci', exact: true })).toBeVisible();
  const paused = await width();
  await checkA11y(page);
  expect(await width()).toBe(paused);
});

test('the panel uses the album color only with ambient backgrounds enabled', async ({
  page,
  browserName
}) => {
  await saveQueue(page, await listener(page, `ambient-${browserName}`, browserName));
  await page.route(/\/api\/albums\/\d+$/, async (route) => {
    const response = await route.fetch();
    await route.fulfill({
      response,
      json: { ...(await response.json()), ambient_color: '#635a43' }
    });
  });
  let ambient = true;
  await page.route('**/api/me/prefs', async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, json: { ...(await response.json()), ambient } });
  });
  await page.goto('/albums');
  await opener(page).click();
  await expect(panel(page)).toHaveCSS('background-image', /linear-gradient/);
  ambient = false;
  await page.reload();
  await opener(page).click();
  await expect(panel(page)).toHaveCSS('background-image', 'none');
  await expect(panel(page)).toHaveCSS('background-color', 'rgb(21, 21, 27)');
});

for (const width of [1440, 390]) {
  test(`the player works above the compact album list at ${width} px`, async ({
    page,
    browserName
  }) => {
    await page.setViewportSize({ width, height: 720 });
    await saveQueue(page, await listener(page, `scroll-${browserName}`, browserName));
    await longLibrary(page);
    await page.goto('/albums');
    await expect(page.locator('[data-index="0"]')).toBeVisible();
    const column = page.locator('.content');
    await column.evaluate((el) => el.scrollTo(0, 2000));
    await expect(page.locator('.list-page .bar.compact h1')).toHaveCSS('font-size', '22px');
    // Once the virtual grid has settled, the player should leave the scroll position untouched.
    const before = await column.evaluate((el) => el.scrollTop);
    const bar = page.getByRole('banner');
    await expect(opener(page)).toBeInViewport({ ratio: 1 });
    // A real click at the visible position, without locator.click() scrolling the button into view.
    const click = async (control: Locator) => {
      await expect(control).toBeVisible();
      const { x, y, width, height } = (await control.boundingBox())!;
      await page.mouse.click(x + width / 2, y + height / 2);
    };
    await click(bar.getByRole('button', { name: 'Riproduci', exact: true }));
    await click(bar.getByRole('button', { name: 'Pausa', exact: true }));
    await expect(bar.getByRole('button', { name: 'Riproduci', exact: true })).toBeVisible();
    await click(opener(page));
    await expect(panel(page)).toBeVisible();
    expect(await column.evaluate((el) => el.scrollTop)).toBe(before);
    await checkA11y(page);
  });
}

test('the top bar and the album title stay reachable while scrolling the tracks', async ({
  page,
  browserName
}) => {
  await page.setViewportSize({ width: 390, height: 520 });
  await saveQueue(page, await listener(page, `island-scroll-${browserName}`, browserName));
  const id = await albumId(page, 'Due rive');
  await page.goto(`/albums/${id}`);
  const bar = page.getByRole('banner');
  const tracks = page.getByRole('region', { name: 'Brani', exact: true });
  await expect(opener(page)).toBeVisible();
  const titleBar = tracks.locator('.top');
  const title = titleBar.getByText('Due rive');
  await expect(title).toHaveCount(0);
  await titleBar.evaluate((el) => window.scrollBy(0, el.getBoundingClientRect().top - 495));
  await expect(titleBar).toBeInViewport();
  await expect(titleBar).not.toBeInViewport({ ratio: 1 });
  await expect(title).toHaveCount(0);

  // Jump from a partially visible heading to a pinned one in a single frame.
  await page.evaluate(() => window.scrollBy(0, 500));
  await expect(title).toBeInViewport({ ratio: 1 });
  await expect(opener(page)).toBeInViewport({ ratio: 1 });
  const top = (await bar.boundingBox())!;
  expect(top.y).toBe(0);
  expect((await titleBar.boundingBox())!.y).toBeCloseTo(top.height, 0);
  await page.evaluate(() => window.scrollTo(0, 0));
  await expect(title).toHaveCount(0);
  await tracks.evaluate((el) => window.scrollBy(0, el.getBoundingClientRect().top + 72));
  await expect(title).toBeInViewport({ ratio: 1 });
  await opener(page).focus();
  await page.keyboard.press('Enter');
  await expect(panel(page)).toBeVisible();
  await checkA11y(page);
});

for (const [path, title] of [
  ['/tracks', 'Brani'],
  ['/settings', 'Impostazioni'],
  ['/settings/library/music', 'Impostazioni']
]) {
  for (const width of [1440, 390]) {
    test(`the player and compact heading stay on screen on ${path} at ${width} px`, async ({
      page,
      browserName
    }) => {
      await page.setViewportSize({ width, height: 520 });
      await newUser(page, `scroll-${browserName}`, 'admin');
      await saveQueue(page, [await trackId(page, 'Lungo')]);
      await page.goto(path);
      const heading = page.getByRole('heading', { level: 1, name: title });
      await expect(heading).toHaveCSS('font-size', '44px');
      await expect(opener(page)).toBeVisible();
      await expect.poll(() => page.evaluate(() => document.body.scrollHeight)).toBeGreaterThan(720);
      await page.evaluate(() => window.scrollTo(0, 300));
      await expect(heading).toHaveCSS('font-size', '22px');
      const bar = (await page.getByRole('banner').boundingBox())!;
      expect(bar.y).toBe(0);
      expect((await heading.boundingBox())!.y).toBeCloseTo(bar.height, 0);
      await expect(opener(page)).toBeInViewport({ ratio: 1 });
      await checkA11y(page);
      await page.evaluate(() => window.scrollTo(0, 0));
      await expect(heading).toHaveCSS('font-size', '44px');
    });
  }
}

test('the full player works from the keyboard', async ({ page, browserName }) => {
  await saveQueue(page, await listener(page, `island-${browserName}`, browserName));
  await page.goto('/albums');
  await opener(page).focus();
  await page.keyboard.press('Enter');
  const full = panel(page);
  await expect(full).toBeVisible();
  await expect(full.getByRole('button', { name: 'Riduci il player' })).toBeFocused();
  await expect(full.getByText('In pausa')).toBeVisible();
  await checkA11y(page);

  const press = async (name: string | RegExp) => {
    await full.getByRole('button', { name, exact: true }).focus();
    await page.keyboard.press('Enter');
  };
  await press('Riproduci');
  await expect(full.getByRole('button', { name: 'Pausa', exact: true })).toBeVisible();
  await expect(full.getByText('In riproduzione')).toBeVisible();
  await checkA11y(page);
  await press('Pausa');
  await expect(full.getByText('In pausa')).toBeVisible();

  // The progress tells the time; the arrows seek.
  const progress = full.getByRole('slider', { name: 'Avanzamento' });
  await expect(progress).toHaveAttribute('aria-valuetext', /^0:0\d di 1:00$/);
  // The track played for a few seconds before the pause: the arrows count from where it stopped.
  const end = Number(await progress.getAttribute('aria-valuenow')) + 12;
  await progress.focus();
  for (let i = 0; i < 12; i++) await page.keyboard.press('ArrowRight');
  await expect(progress).toHaveAttribute('aria-valuenow', String(end));
  await expect(progress).toHaveAttribute('aria-valuetext', `0:${end} di 1:00`);
  // The 56 bars of the progress, in the accent up to the position.
  await expect(full.locator('.bars span')).toHaveCount(56);
  await expect(full.locator('.bars .played')).toHaveCount(Math.ceil((56 * end) / 60));

  const volume = full.getByRole('slider', { name: 'Volume' });
  await expect(volume).toHaveAttribute('aria-valuetext', '100%');
  await volume.focus();
  await page.keyboard.press('ArrowLeft');
  await expect(volume).toHaveAttribute('aria-valuetext', '95%');

  for (const name of ['Muto', 'Riproduzione casuale']) {
    const toggle = full.getByRole('button', { name, exact: true });
    await expect(toggle).toHaveAttribute('aria-pressed', 'false');
    await press(name);
    await expect(toggle).toHaveAttribute('aria-pressed', 'true');
  }
  // Repeat: off, the queue, the track, off.
  await press('Ripeti');
  await expect(full.getByRole('button', { name: 'Ripeti', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await press('Ripeti');
  await expect(full.getByRole('button', { name: 'Ripeti il brano' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await press('Ripeti il brano');
  await expect(full.getByRole('button', { name: 'Ripeti', exact: true })).toHaveAttribute(
    'aria-pressed',
    'false'
  );
  await press('Riproduzione casuale');

  // Next: Lungo does not come back, the queue stops on its last track.
  await press('Brano successivo');
  await expect(opener(page)).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(full).toBeHidden();
  await expect(page.getByRole('button', { name: /^Apri il player/ })).toBeFocused();
});

test('"Prossimi" moves and removes the next tracks', async ({ page, browserName }) => {
  await saveQueue(page, await listener(page, `island-${browserName}`, browserName));
  await page.goto('/albums');
  await opener(page).click();
  const rows = panel(page).getByRole('listitem');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText('Blu');
  await expect(panel(page).getByRole('button', { name: 'Sposta su: Blu' })).toBeDisabled();
  await checkA11y(page);

  await panel(page).getByRole('button', { name: 'Sposta giù: Blu' }).click();
  await expect(rows.nth(0)).toContainText('traccia_03_finale(1)');
  await expect(rows.nth(1)).toContainText('Blu');

  await panel(page).getByRole('button', { name: 'Rimuovi dalla coda: Blu' }).focus();
  await page.keyboard.press('Enter');
  await expect(rows).toHaveCount(1);
  await expect(
    panel(page).getByRole('button', { name: 'Rimuovi dalla coda: traccia_03_finale(1)' })
  ).toBeFocused();
  // The change reaches the server.
  await expect
    .poll(
      async () =>
        ((await (await page.request.get('/api/me/queue')).json()) as { tracks: unknown[] }).tracks
          .length,
      { timeout: 10_000 }
    )
    .toBe(2);
});

test('"Prossimi" moves a track past the disabled ones it hides', async ({ page, browserName }) => {
  const [lungo, blu, finale] = await listener(page, `island-${browserName}`, browserName);
  const disabled = await page.request.put(`/api/disabled-tracks/${blu}`, {
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(disabled.ok()).toBe(true);
  await saveQueue(page, [lungo, finale, blu, lungo]);
  await page.goto('/albums');
  await opener(page).click();
  const rows = panel(page).getByRole('listitem');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText('traccia_03_finale(1)');

  await panel(page).getByRole('button', { name: 'Sposta giù: traccia_03_finale(1)' }).click();
  await expect(rows.nth(0)).toContainText('Lungo');
  await expect(rows.nth(1)).toContainText('traccia_03_finale(1)');
  await expect(
    panel(page).getByRole('button', { name: 'Sposta giù: traccia_03_finale(1)' })
  ).toBeDisabled();

  await panel(page).getByRole('button', { name: 'Sposta su: traccia_03_finale(1)' }).click();
  await expect(rows.nth(0)).toContainText('traccia_03_finale(1)');
});
