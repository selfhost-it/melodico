import { coverColumns } from '../src/lib/components/cover';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { longLibrary } from './long-lists';

test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });

type Frame = { columns: number; width: number; height: number; scroll: number };
type GridWindow = Window & { framesOfGrid?: Frame[] };

test('the first grid frame has the right columns and height, also on Back', async ({
  page,
  browserName
}) => {
  await newUser(page, `grid-paint-${browserName}`);
  await longLibrary(page);
  // Register before the app so a width change deferred to its next frame is visible here.
  await page.addInitScript(() => {
    const frames: Frame[] = [];
    (window as GridWindow).framesOfGrid = frames;
    let previous: Element | null = null;
    const sample = () => {
      const grid = document.querySelector('.in-page > [role="list"]');
      const row = grid?.querySelector('.row');
      if (grid && grid !== previous && row) {
        frames.push({
          columns: row.childElementCount,
          width: grid.clientWidth,
          height: grid.clientHeight,
          scroll: document.querySelector('.content')!.scrollTop
        });
        previous = grid;
      }
      if (frames.length < 2) requestAnimationFrame(sample);
    };
    requestAnimationFrame(sample);
  });
  const firstFrame = async (index: number) => {
    const read = () => page.evaluate((i) => (window as GridWindow).framesOfGrid![i], index);
    await expect.poll(read).toBeDefined();
    const frame = await read();
    const columns = coverColumns(frame.width, 'medium', 24);
    expect(columns).toBeGreaterThan(3);
    expect(frame.columns).toBe(columns);
    const cell = (frame.width - 24 * (columns - 1)) / columns;
    expect(frame.height).toBe(Math.ceil(624 / columns) * Math.ceil(cell + 56 + 32));
    return frame;
  };

  await page.goto('/albums?sort=title&view=grid');
  await firstFrame(0);
  const column = page.locator('.content');
  await column.evaluate((el) => void (el.scrollTop = 5000));
  await expect(page.locator('[data-index="0"]')).toHaveCount(0);
  // Click the sticky toolbar where it is. Scrolling the button into view would
  // change the very position we want to carry through both view switches.
  const view = page.getByRole('button', { name: 'Vista a elenco' });
  await expect(view).toBeInViewport({ ratio: 1 });
  const { x, y, width, height } = (await view.boundingBox())!;
  expect(await column.evaluate((el) => el.scrollTop)).toBe(5000);
  await page.mouse.click(x + width / 2, y + height / 2);
  await expect(page.getByRole('table', { name: 'Album' })).toBeVisible();
  expect(await column.evaluate((el) => el.scrollTop)).toBe(5000);
  await page.goBack();
  await expect(page).toHaveURL(/view=grid/);
  expect((await firstFrame(1)).scroll).toBe(5000);
  await checkA11y(page);
});

test('a resize with the same columns updates row spacing through the last album', async ({
  page,
  browserName
}) => {
  await newUser(page, `grid-width-${browserName}`);
  await longLibrary(page);
  await page.goto('/albums?sort=title&view=grid');
  const grid = page.getByRole('list', { name: 'Album' });
  const rows = grid.locator('.row');
  await expect(rows.nth(1)).toBeVisible();
  const width = await grid.evaluate((el) => el.clientWidth);
  const columns = coverColumns(width, 'medium', 24);
  const spacing = (w: number) => Math.ceil((w - 24 * (columns - 1)) / columns + 56 + 32);
  const distance = () =>
    rows.evaluateAll(([a, b]) => b.getBoundingClientRect().top - a.getBoundingClientRect().top);
  await expect.poll(distance).toBe(spacing(width));
  const delta = coverColumns(width + 60, 'medium', 24) === columns ? 60 : -60;
  await page.setViewportSize({ width: 1440 + delta, height: 900 });
  await expect.poll(() => grid.evaluate((el) => el.clientWidth)).toBe(width + delta);
  await expect(rows.first().getByRole('listitem')).toHaveCount(columns);
  await expect.poll(distance).toBe(spacing(width + delta));
  await page.locator('.content').evaluate((el) => void (el.scrollTop = el.scrollHeight));
  await expect(grid.locator('[data-index="623"]')).toBeInViewport({ ratio: 1 });
  await checkA11y(page);
});
