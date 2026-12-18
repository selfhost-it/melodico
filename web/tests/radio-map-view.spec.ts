import type { Locator, Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { catalog, spotOf } from './radio';

// The size of the radio map and its buttons: the wheel belongs to the page.
test.use({ locale: 'it-IT' });

const EUROPE = 'Europa: 4 stazioni. Apri';

async function open(page: Page, name: string): Promise<{ map: Locator; fresh: Locator }> {
  await newUser(page, name);
  await catalog(page);
  await page.goto('/radio');
  const map = page.getByRole('region', { name: 'Mappa delle radio' });
  await expect(map.getByRole('button', { name: EUROPE })).toBeVisible();
  const fresh = page.getByRole('region', { name: '6 stazioni nel mondo' });
  await expect(fresh.getByRole('listitem')).toHaveCount(6);
  return { map, fresh };
}

/** Where the marker of Europe is on the land drawn, as shares of its width and height. */
function onLand(map: Locator): Promise<[number, number]> {
  return map.getByRole('button', { name: EUROPE }).evaluate((marker) => {
    const land = marker.closest('section')!.querySelector('.land')!.getBoundingClientRect();
    const box = marker.getBoundingClientRect();
    return [
      (box.left + box.width / 2 - land.left) / land.width,
      (box.top + box.height / 2 - land.top) / land.height
    ] as [number, number];
  });
}

test.describe('on a desktop', () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test('the wheel over the map scrolls the page and never zooms', async ({ page, browserName }) => {
    const { map, fresh } = await open(page, `radio-wheel-${browserName}`);
    const zoomOut = map.getByRole('button', { name: 'Riduci lo zoom' });
    const before = await spotOf(map, EUROPE);
    await expect(fresh.getByRole('listitem').last()).not.toBeInViewport();
    await map.hover();
    await page.mouse.wheel(0, 2000);
    await expect(fresh.getByRole('listitem').last()).toBeInViewport();
    await page.mouse.wheel(0, -2000);
    await expect(page.getByRole('heading', { level: 1, name: 'Radio' })).toBeInViewport();
    // A pinch on a trackpad arrives as the wheel with Ctrl. Dispatched: a real one would zoom the page,
    // which Firefox keeps for the tests that follow.
    const pinch = { deltaY: -300, ctrlKey: true };
    await map.locator('svg').first().dispatchEvent('wheel', pinch);
    await expect(zoomOut).toBeDisabled();
    expect(await spotOf(map, EUROPE)).toEqual(before);
  });

  test('buttons zoom and move the map, and stop at its edges', async ({ page, browserName }) => {
    const { map } = await open(page, `radio-arrows-${browserName}`);
    const move = (way: string) => map.getByRole('button', { name: `Sposta la vista ${way}` });
    const ways = ['a sinistra', 'a destra', 'in alto', 'in basso'];
    for (const way of ways) await expect(move(way)).toBeDisabled();
    const zoomIn = map.getByRole('button', { name: 'Ingrandisci la mappa' });
    await zoomIn.click();
    for (const way of ways) await expect(move(way)).toBeEnabled();
    // A button is lighter under the pointer (--surface-high), and goes back after it (--surface-menu).
    await expect(zoomIn).toHaveCSS('background-color', 'rgb(42, 42, 51)');
    await map.getByRole('button', { name: 'Riduci lo zoom' }).hover();
    await expect(zoomIn).toHaveCSS('background-color', 'rgb(26, 26, 34)');
    await checkA11y(page);

    // The view goes left: Europe goes right, up to the edge.
    const [left] = await spotOf(map, EUROPE);
    await move('a sinistra').focus();
    await page.keyboard.press('Enter');
    await expect(move('a sinistra')).toBeDisabled();
    await expect.poll(async () => (await spotOf(map, EUROPE))[0]).toBeGreaterThan(left + 10);
    await expect(move('a destra')).toBeEnabled();
    await move('in alto').click();
    await expect(move('in alto')).toBeDisabled();
    await move('a destra').click();

    // A drag moves it too.
    const [x] = await spotOf(map, EUROPE);
    const box = (await map.boundingBox())!;
    await page.mouse.move(box.x + box.width * 0.3, box.y + box.height * 0.6);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width * 0.4, box.y + box.height * 0.6, { steps: 4 });
    await page.mouse.up();
    await expect.poll(async () => (await spotOf(map, EUROPE))[0]).toBeCloseTo(x + 10, 0);

    // The closest zoom turns the button off; the world view brings everything back.
    while (await zoomIn.isEnabled()) await zoomIn.click();
    await map.getByRole('button', { name: 'Torna alla vista del mondo' }).click();
    for (const way of ways) await expect(move(way)).toBeDisabled();
    await expect(zoomIn).toBeEnabled();
  });
});

test.describe('on a large screen', () => {
  test.use({ viewport: { width: 2560, height: 1440 } });

  test('the map stays 600 px high and its markers on their land', async ({ page, browserName }) => {
    const { map, fresh } = await open(page, `radio-large-${browserName}`);
    // The section also holds the buttons: the size to check is the one of the drawing.
    const { width, height } = (await map.locator('.view').boundingBox())!;
    expect(Math.round(height)).toBeLessThanOrEqual(600);
    expect(width).toBeGreaterThan(2000);
    const [x, y] = await onLand(map);
    await map.hover();
    await page.mouse.wheel(0, 1000);
    await expect(fresh.getByRole('listitem').last()).toBeInViewport();

    await page.setViewportSize({ width: 1024, height: 900 });
    await expect.poll(async () => (await map.boundingBox())!.width).toBeLessThan(1024);
    const small = await onLand(map);
    expect(small[0]).toBeCloseTo(x, 2);
    expect(small[1]).toBeCloseTo(y, 2);
  });
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('the buttons stand below the map, which takes less than half the screen', async ({
    page,
    browserName
  }) => {
    const { map } = await open(page, `radio-small-${browserName}`);
    const box = (await map.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(390);
    expect(box.height).toBeLessThan(844 / 2);
    const drawing = (await map.locator('svg').first().boundingBox())!;
    for (const name of ['Ingrandisci la mappa', 'Sposta la vista a sinistra', 'Sorprendimi']) {
      const button = (await map.getByRole('button', { name }).boundingBox())!;
      expect(button.y).toBeGreaterThanOrEqual(drawing.y + drawing.height);
      expect(button.height).toBeGreaterThanOrEqual(44);
    }
    await checkA11y(page);
  });
});
