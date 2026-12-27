import type { Page } from '@playwright/test';
import { mute, newUser, queued } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { albumId } from './library';
import { holdStreams, startAndPause } from './row-click';

// A click anywhere on a row of the album page plays its track, against the test server (tests/server.sh). "Due
// rive" has two discs of two tracks, "Player" the only long one. Each test has a user of its own; an album
// without a cover answers 404 to the head of its menu, and the browser reports it.
test.use({ expectedErrors: [/status of 404/] });

/** The album `title` as a new user; resolves the ids of its tracks by title. */
async function open(page: Page, browserName: string, title: string): Promise<Map<string, number>> {
  await newUser(page, `album-row-${browserName}`);
  await mute(page, browserName === 'firefox');
  const id = await albumId(page, title);
  const album = (await (await page.request.get(`/api/albums/${id}`)).json()) as {
    discs: { tracks: { id: number; title: string }[] }[];
  };
  await page.goto(`/albums/${id}`);
  await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();
  return new Map(album.discs.flatMap((d) => d.tracks).map((t) => [t.title, t.id]));
}

// The full player lists the next tracks too.
const table = (page: Page) => page.getByRole('region', { name: 'Tracks' });
const row = (page: Page, title: string) =>
  table(page)
    .getByRole('listitem')
    .filter({ has: page.getByText(title, { exact: true }) });
const play = (page: Page, title: string) => row(page, title).locator('.play');
const current = (page: Page) => table(page).locator('li.current');

test('a click on any part of a row plays the list as shown, and another one pauses it', async ({
  page,
  browserName
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await holdStreams(page);
  const ids = await open(page, browserName, 'Due rive');
  const queue = (...titles: string[]) => titles.map((title) => ids.get(title));

  // By disc: the title, the space after it, the plays, the length and the quality.
  const discs = queue('Sponda', 'Guado', 'Riva', 'Foce');
  for (const [i, title, part] of [
    [2, 'Riva', '.text'],
    [0, 'Sponda', '.plays'],
    [3, 'Foce', '.duration'],
    [1, 'Guado', '.quality']
  ] as const) {
    const saved = await startAndPause(page, row(page, title).locator(part), play(page, title));
    expect(saved).toMatchObject({ track_ids: discs, current_index: i });
  }
  // The empty end of the title cell.
  const title = row(page, 'Riva').locator('.title');
  await title.click({ position: { x: (await title.boundingBox())!.width - 10, y: 10 } });
  await expect(play(page, 'Riva')).toHaveAccessibleName('Pause Riva');
  await checkA11y(page);

  // Sorted by title, Z to A.
  await page.getByRole('button', { name: 'Sort by title, A to Z' }).click();
  await page.getByRole('button', { name: 'Sort by title, Z to A' }).click();
  let saved = await startAndPause(page, row(page, 'Guado').locator('.text'), play(page, 'Guado'));
  expect(saved).toMatchObject({
    track_ids: queue('Sponda', 'Riva', 'Guado', 'Foce'),
    current_index: 2
  });

  // "Only 4 stars and up".
  for (const title of ['Guado', 'Foce'])
    await row(page, title).getByRole('button', { name: '4 stars' }).click();
  await page.getByRole('button', { name: 'Only 4 stars and up' }).click();
  await expect(row(page, 'Riva')).toHaveCount(0);
  saved = await startAndPause(page, row(page, 'Foce').locator('.text'), play(page, 'Foce'));
  expect(saved).toMatchObject({ track_ids: queue('Guado', 'Foce'), current_index: 1 });
});

test('a double click starts the track and leaves it playing; one click pauses and resumes', async ({
  page,
  browserName
}) => {
  await open(page, browserName, 'Player');
  const [title, button] = [row(page, 'Lungo').locator('.text'), play(page, 'Lungo')];
  await title.dblclick();
  await expect(button).toHaveAccessibleName('Pause Lungo');
  await title.click();
  await expect(button).toHaveAccessibleName('Play Lungo');
  await title.click();
  await expect(button).toHaveAccessibleName('Pause Lungo');
  // The Play button follows the same rule.
  await button.click();
  await expect(button).toHaveAccessibleName('Play Lungo');
  await button.dblclick();
  await expect(button).toHaveAccessibleName('Pause Lungo');
});

test('the link, the stars, the heart and the menu of a row start nothing', async ({
  page,
  browserName
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await holdStreams(page);
  await open(page, browserName, 'Due rive');
  const riva = row(page, 'Riva');
  await riva.getByRole('button', { name: '3 stars' }).click();
  await expect(riva.getByRole('button', { name: '3 stars' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await riva.getByRole('button', { name: 'Add Riva to favorites' }).click();
  await expect(riva.getByRole('button', { name: 'Remove Riva from favorites' })).toBeVisible();
  // The empty space beside the stars and beside the menu.
  for (const part of ['.rating', '.actions'])
    await riva.locator(part).click({ position: { x: 2, y: 2 } });
  await expect(current(page)).toHaveCount(0);

  // With a menu open, from the button or from a right click, a click on a row only closes it: the
  // press does, before the click comes.
  const menu = page.getByRole('menu', { name: 'Actions for Riva' });
  const sponda = row(page, 'Sponda').locator('.text');
  const click = async () => {
    const { x, y } = (await sponda.boundingBox())!;
    await page.mouse.move(x + 4, y + 4);
    await page.mouse.down();
    await expect(menu).toBeHidden();
    await page.mouse.up();
  };
  await riva.getByRole('button', { name: 'More actions for Riva' }).click();
  await expect(menu).toBeVisible();
  await click();
  await riva.locator('.text').click({ button: 'right' });
  await expect(menu).toBeVisible();
  await checkA11y(page);
  await click();
  await expect(current(page)).toHaveCount(0);
  await click();
  await expect(play(page, 'Sponda')).toHaveAccessibleName('Pause Sponda');

  await row(page, 'Foce').getByRole('link', { name: 'Lago Nero' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Lago Nero' })).toBeVisible();
  await expect(page.getByRole('button', { name: /^Open the player: Sponda/ })).toBeVisible();
});

test('a click that closes the full player starts and pauses nothing', async ({
  page,
  browserName
}) => {
  await holdStreams(page);
  await open(page, browserName, 'Due rive');
  const [sponda, riva] = ['Sponda', 'Riva'].map((title) => row(page, title).locator('.text'));
  await sponda.click();
  const player = page.getByRole('region', { name: 'Player' });
  // Another track, by its row and by its Play button, then the one that plays.
  for (const target of [riva, play(page, 'Riva'), sponda]) {
    await page.getByRole('button', { name: /^Open the player/ }).click();
    await expect(player).toBeVisible();
    await target.click();
    await expect(player).toHaveCount(0);
    await expect(play(page, 'Sponda')).toHaveAccessibleName('Pause Sponda');
  }
  await riva.click();
  await expect(play(page, 'Riva')).toHaveAccessibleName('Pause Riva');
  await checkA11y(page);
});

test('a disabled track does not start, and its row shows no hand', async ({
  page,
  browserName
}) => {
  await holdStreams(page);
  await open(page, browserName, 'Due rive');
  const cells = (title: string) => row(page, title).locator('.cells');
  await expect(cells('Foce')).toHaveCSS('cursor', 'pointer');
  await row(page, 'Foce').getByRole('button', { name: 'More actions for Foce' }).click();
  await page.getByRole('menuitem', { name: /^Disable/ }).click();
  await expect(play(page, 'Foce')).toHaveAccessibleName('Foce: track disabled');
  await expect(cells('Foce')).toHaveCSS('cursor', 'auto');
  await row(page, 'Foce').locator('.text').click();
  // Forced: the button is there for the keyboard, and says that it is disabled.
  await play(page, 'Foce').click({ force: true });
  await expect(current(page)).toHaveCount(0);
  await expect(page.getByRole('button', { name: /^Open the player/ })).toHaveCount(0);
});

test('the keyboard reaches the Play button, and nothing else is new on the row', async ({
  page,
  browserName
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await holdStreams(page);
  await open(page, browserName, 'Due rive');
  const guado = row(page, 'Guado');
  // Play, the artist, five stars, the heart and the menu.
  await expect(guado.locator('a, button, [tabindex="0"]')).toHaveCount(9);
  await play(page, 'Guado').focus();
  await page.keyboard.press('Enter');
  await expect(play(page, 'Guado')).toHaveAccessibleName('Pause Guado');
  await page.keyboard.press('Space');
  await expect(play(page, 'Guado')).toHaveAccessibleName('Play Guado');
  if (browserName === 'webkit') return; // Safari skips links and buttons with Tab by default.
  await page.keyboard.press('Tab');
  await expect(guado.getByRole('link')).toBeFocused();
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test('a tap on a row plays it; a long press opens its menu and starts nothing', async ({
    page,
    browserName
  }) => {
    await holdStreams(page);
    const ids = await open(page, browserName, 'Due rive');
    const title = row(page, 'Guado').locator('.text');
    const menu = page.getByRole('menu', { name: 'Actions for Guado' });
    await row(page, 'Foce').scrollIntoViewIfNeeded();
    const { x, y } = (await title.boundingBox())!;
    await title.dispatchEvent('pointerdown', {
      pointerType: 'touch',
      isPrimary: true,
      clientX: x + 4,
      clientY: y + 4
    });
    await expect(menu).toBeVisible();
    // The click that some browsers send as the finger goes up.
    await title.dispatchEvent('click', { detail: 1 });
    await expect(menu).toBeVisible();
    await expect(current(page)).toHaveCount(0);
    await checkA11y(page);
    // A tap outside closes the menu, on a row too.
    const other = (await row(page, 'Sponda').locator('.text').boundingBox())!;
    await page.touchscreen.tap(other.x + 4, other.y + 4);
    await expect(menu).toBeHidden();
    await expect(current(page)).toHaveCount(0);

    const saved = await queued(page, () => title.tap());
    await expect(play(page, 'Guado')).toHaveAccessibleName('Pause Guado');
    const queue = { track_ids: [...ids.values()], current_index: 1, position_ms: 0 };
    expect(saved).toMatchObject({ ...queue, automatic: false });
    await checkA11y(page);

    // Two single taps, a second apart. The row ignores the second click of a double tap.
    await page.waitForTimeout(1000);
    const [paused] = await Promise.all([
      queued(page, () => title.tap()),
      expect(play(page, 'Guado')).toHaveAccessibleName('Play Guado')
    ]);
    expect(paused).toMatchObject({ ...queue, automatic: true });

    // Below the full player too, a tap on a row only closes it.
    await page.getByRole('button', { name: /^Open the player/ }).tap();
    const player = page.getByRole('region', { name: 'Player' });
    await expect(player).toBeVisible();
    await row(page, 'Foce').locator('.text').tap();
    await expect(player).toHaveCount(0);
    await expect(current(page)).toContainText('Guado');
  });
});
