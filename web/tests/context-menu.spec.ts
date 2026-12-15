import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';

// The context menu stays inside the screen wherever it opens: on a phone, by a long press
// near the middle, the right edge and the bottom; on a desktop, by a right click near the right edge
// and the bottom, still at the pointer. On the rows of Tracks; every context menu is ContextMenu.svelte.
// The albums of the edge library have no cover: the head of the menu answers 404.
test.use({ expectedErrors: [/status of 404/] });

type Spot = 'middle' | 'right' | 'bottom';

/** The Tracks page with its rows, as a new user. */
async function open(page: Page, prefix: string) {
  await newUser(page, prefix);
  await page.goto('/tracks');
  await expect(page.locator('.tracks [data-index="0"]')).toBeVisible();
}

/** The point on a row of Tracks nearest to the middle, the right edge or the bottom of the screen. */
async function spot(page: Page, where: Spot) {
  const rows = page.locator('.tracks [data-index]');
  // A row in the middle of the screen, or the last row drawn at its bottom: the list draws more below.
  if (where === 'bottom') await rows.last().evaluate((row) => row.scrollIntoView({ block: 'end' }));
  else await rows.nth(1).evaluate((row) => row.scrollIntoView({ block: 'center' }));
  const point = await page.evaluate((where) => {
    const [w, h] = [innerWidth, innerHeight];
    const onRow = (x: number, y: number) =>
      document.elementFromPoint(x, y)?.closest('.tracks [data-index]') != null;
    const x0 = where === 'right' ? w - 6 : w / 2;
    const y0 = where === 'bottom' ? h - 6 : h / 2;
    // Leftwards, and up and down from there (only up from the bottom), past a fixed bar or a gap.
    for (let d = 0; d < h / 2; d += 4)
      for (const dy of where === 'bottom' ? [-d] : [d, -d])
        for (let dx = 0; dx < w / 4; dx += 4)
          if (onRow(x0 - dx, y0 + dy)) return { x: x0 - dx, y: y0 + dy };
    return null;
  }, where);
  expect(point, `a row near the ${where} of the screen`).not.toBeNull();
  const { width, height } = page.viewportSize()!;
  if (where === 'right') expect(point!.x).toBeGreaterThan(width * 0.75);
  if (where === 'bottom') expect(point!.y).toBeGreaterThan(height * 0.6);
  return point!;
}

/** Holds a touch on (x, y): the pointerdown of a finger, as a phone sends it (long-press.spec.ts). */
async function longPress(page: Page, { x, y }: { x: number; y: number }) {
  const target = await page.evaluateHandle(([x, y]) => document.elementFromPoint(x, y)!, [x, y]);
  await target.dispatchEvent('pointerdown', {
    pointerType: 'touch',
    isPrimary: true,
    clientX: x,
    clientY: y
  });
}

/** The menu shows whole: its box and the box of each entry are inside the screen. */
async function expectInside(page: Page) {
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem').first()).toBeVisible();
  // The pixels past each edge of the screen, of the menu and of its widest entry.
  const past = () =>
    menu.evaluate((menu) => {
      const boxes = [menu, ...menu.querySelectorAll('[role="menuitem"]')].map((e) =>
        e.getBoundingClientRect()
      );
      const most = (f: (r: DOMRect) => number) => Math.round(Math.max(0, ...boxes.map(f)));
      return {
        left: most((r) => -r.left),
        right: most((r) => r.right - innerWidth),
        top: Math.round(Math.max(0, -boxes[0].top)),
        bottom: Math.round(Math.max(0, boxes[0].bottom - innerHeight))
      };
    });
  await expect.poll(past).toEqual({ left: 0, right: 0, top: 0, bottom: 0 });
  for (const item of await menu.getByRole('menuitem').all()) await expect(item).toBeVisible();
  return menu;
}

for (const viewport of [
  { width: 390, height: 844 },
  { width: 320, height: 568 }
]) {
  test.describe(`on a phone ${viewport.width} px wide`, () => {
    test.use({ viewport, hasTouch: true });

    for (const where of ['middle', 'right', 'bottom'] as const) {
      test(`a long press near the ${where} opens the menu inside the screen`, async ({
        page,
        browserName
      }) => {
        test.skip(browserName === 'firefox', 'the phones are Chromium (Android) and WebKit (iOS)');
        await open(page, `menu-phone-${viewport.width}-${where}-${browserName}`);
        await longPress(page, await spot(page, where));
        await expectInside(page);
        if (where === 'middle') await checkA11y(page);
      });
    }
  });
}

test('a right click opens the menu at the pointer and inside the window', async ({
  page,
  browserName
}) => {
  await open(page, `menu-desktop-${browserName}`);
  for (const where of ['middle', 'right', 'bottom'] as const) {
    const at = await spot(page, where);
    await page.mouse.click(at.x, at.y, { button: 'right' });
    const box = (await (await expectInside(page)).boundingBox())!;
    if (where === 'middle') {
      // Its corner at the pointer, as a menu of the system.
      expect(Math.abs(box.x - at.x)).toBeLessThanOrEqual(4);
      expect(Math.abs(box.y - at.y)).toBeLessThanOrEqual(8);
      await checkA11y(page);
    }
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toBeHidden();
  }
});
