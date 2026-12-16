import type { Page } from '@playwright/test';
import { listener, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';

// The frame of the player island, against the test server (tests/server.sh): the compact island is as
// wide as the full player and framed in the accent, so the full player grows downwards only.
test.use({ locale: 'it-IT' });

const lime = 'rgb(198, 244, 50)';
/** The other accents of Profilo and their color. */
const accents = {
  orange: 'rgb(255, 106, 61)',
  periwinkle: 'rgb(140, 155, 255)',
  teal: 'rgb(47, 211, 198)'
};

const island = (page: Page) => page.getByRole('banner').locator('.wrap > .island');
const panel = (page: Page) => page.locator('#player-panel');

/** The width without transforms (the hover zoom of the island) and the edges on screen. */
function frame(page: Page, selector: string) {
  return page.locator(selector).evaluate((el) => {
    const box = el.getBoundingClientRect();
    return {
      width: (el as HTMLElement).offsetWidth,
      left: box.left,
      right: box.right,
      color: getComputedStyle(el).borderTopColor,
      border: getComputedStyle(el).borderTopWidth
    };
  });
}

/** Opens the full player from the keyboard, so that no pointer zooms the island, and waits for it. */
async function openPanel(page: Page) {
  await page.getByRole('button', { name: /^Apri il player/ }).focus();
  await page.keyboard.press('Enter');
  await expect(panel(page)).toBeVisible();
  await expect
    .poll(() =>
      panel(page).evaluate(
        (el) => el.getAnimations().filter((a) => a.playState === 'running').length
      )
    )
    .toBe(0);
}

for (const width of [1440, 1280]) {
  test(`at ${width} px the island is as wide as the full player, both in the accent`, async ({
    page,
    browserName
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await saveQueue(page, await listener(page, `isola-${width}-${browserName}`, browserName));
    await page.goto('/albums');
    await expect(island(page)).toBeVisible();
    const compact = await frame(page, 'header .wrap > .island');
    expect(compact.width).toBe(440);
    expect(compact.color).toBe(lime);
    // A short title stays on the left, the equalizer goes to the right, next to Play.
    const open = await frame(page, 'header .wrap > .island > .open');
    const eq = await frame(page, 'header .wrap > .island .eq');
    expect(open.right - eq.right).toBeLessThanOrEqual(10);

    await openPanel(page);
    const full = await frame(page, '#player-panel');
    expect(full.width).toBe(440);
    expect(Math.abs(full.right - compact.right)).toBeLessThanOrEqual(1);
    expect(full.color).toBe(lime);
    expect(full.border).toBe(compact.border);
    await checkA11y(page);

    // Another accent, chosen in Profilo: the frame follows it.
    for (const [accent, color] of Object.entries(accents)) {
      await page.evaluate((accent) => (document.documentElement.dataset.accent = accent), accent);
      await expect(panel(page)).toHaveCSS('border-top-color', color);
      await expect(island(page)).toHaveCSS('border-top-color', color);
    }
  });
}

// 801 px is the narrowest window with the sidebar open: there the island takes the most from the search.
for (const width of [801, 1024]) {
  test(`at ${width} px with the sidebar the search stays usable next to the island`, async ({
    page,
    browserName
  }) => {
    await page.setViewportSize({ width, height: 768 });
    await saveQueue(page, await listener(page, `isola-${width}-${browserName}`, browserName));
    await page.goto('/albums');
    await expect(island(page)).toBeVisible();
    await expect(page.locator('nav.sidebar')).toBeVisible();
    const search = await frame(page, 'header .search');
    const compact = await frame(page, 'header .wrap > .island');
    expect(search.width).toBeGreaterThanOrEqual(180);
    expect(search.right).toBeLessThanOrEqual(compact.left);
    // The island keeps its title and Play inside its frame.
    await expect(island(page).locator('.text')).toBeVisible();
    await expect(island(page).getByRole('button', { name: /^(Riproduci|Pausa)/ })).toBeInViewport({
      ratio: 1
    });
    expect(compact.right).toBeLessThanOrEqual(width);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)
    ).toBeLessThanOrEqual(0);
  });
}

const long = 'Blood Upon the Snow (from "God of War Ragnarök") (Instrumental Version)';

/** Puts `text` in the title of the full player (the test library has short titles only). */
function retitle(page: Page, text: string) {
  return page.locator('#player-panel .title').evaluate((el, text) => (el.textContent = text), text);
}

/** The lines the title takes on screen, and whether it cuts its text. */
function titleLines(page: Page) {
  return page.locator('#player-panel .title').evaluate((el) => ({
    lines: Math.round(el.clientHeight / parseFloat(getComputedStyle(el).lineHeight)),
    // Half a line of slack: the glyphs of one line can reach past a line-height of 1.05.
    cut: el.scrollHeight - el.clientHeight > parseFloat(getComputedStyle(el).lineHeight) / 2
  }));
}

test('the full player cuts a long title after two lines', async ({ page, browserName }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await saveQueue(page, await listener(page, `titolo-${browserName}`, browserName));
  await page.goto('/albums');
  await openPanel(page);
  const title = panel(page).locator('.title');
  await expect(title).toHaveCSS('font-size', '22px');
  // A short title: one line, nothing cut. The tooltip tells the whole title.
  expect(await titleLines(page)).toEqual({ lines: 1, cut: false });
  await expect(title).toHaveAttribute('title', 'Lungo');

  await retitle(page, long);
  expect(await titleLines(page)).toEqual({ lines: 2, cut: true });
  // The text ends at most 4 px below the cover, and the waveform stays where it is however long the title.
  const below = () =>
    page.locator('#player-panel').evaluate((el) => ({
      text: el.querySelector('.meta')!.getBoundingClientRect().bottom,
      cover: el.querySelector('.art')!.getBoundingClientRect().bottom,
      waveform: el.querySelector('.time')!.getBoundingClientRect().top
    }));
  const two = await below();
  expect(two.text - two.cover).toBeLessThanOrEqual(4);
  await retitle(page, `${long} ${long} ${long}`);
  expect((await below()).waveform).toBe(two.waveform);

  // Artist and album keep to one line, and the clip of that line leaves the focus ring of each link
  // (2 px wide, 2 px away: app.css) whole.
  const links = panel(page).locator('.links');
  const ring = await links.evaluate((el) => {
    const line = el.getBoundingClientRect();
    return [...el.querySelectorAll('a')].map((a) => {
      const box = a.getBoundingClientRect();
      return (
        box.left - 4 >= line.left &&
        box.top - 4 >= line.top &&
        box.bottom + 4 <= line.bottom &&
        (box.right + 4 <= line.right || box.left > line.right)
      );
    });
  });
  expect(ring.length).toBeGreaterThan(0);
  expect(ring).toEqual(ring.map(() => true));
  await links.evaluate((el) => el.append(' · Una raccolta dal nome davvero lunghissimo'.repeat(4)));
  await expect(links).toHaveCSS('white-space', 'nowrap');
  await expect(links).toHaveCSS('text-overflow', 'ellipsis');
  expect(await links.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
  await checkA11y(page);
});

test('on a phone the long title takes two lines and the player fits', async ({
  page,
  browserName
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await saveQueue(page, await listener(page, `titolo-tel-${browserName}`, browserName));
  await page.goto('/albums');
  await openPanel(page);
  await retitle(page, long);
  expect(await titleLines(page)).toEqual({ lines: 2, cut: true });
  await expect(panel(page).getByRole('button', { name: 'Riduci il player' })).toBeInViewport({
    ratio: 1
  });
  await expect(panel(page)).toBeInViewport({ ratio: 1 });
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)
  ).toBeLessThanOrEqual(0);
});

/** Presses "Riduci il player" or Escape and reports, a frame later, the panel still on screen and how it moves. */
function closeAndWatch(page: Page, how: 'button' | 'escape') {
  return page.evaluate(async (how) => {
    const panel = document.getElementById('player-panel')!;
    if (how === 'button') panel.querySelector<HTMLButtonElement>('.reduce')!.click();
    else panel.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await new Promise((done) => requestAnimationFrame(done));
    const moves = panel
      .getAnimations()
      .filter((a) => a.playState === 'running')
      .flatMap((a) => (a.effect as KeyframeEffect).getKeyframes())
      .flatMap((frame) => Object.keys(frame));
    return {
      shown: panel.isConnected,
      transform: moves.includes('transform'),
      fade: moves.includes('opacity')
    };
  }, how);
}

test('the full player shrinks back into the island as it closes', async ({ page, browserName }) => {
  await saveQueue(page, await listener(page, `chiusura-${browserName}`, browserName));
  await page.goto('/albums');
  await openPanel(page);
  expect(await closeAndWatch(page, 'button')).toEqual({ shown: true, transform: true, fade: true });
  await expect(panel(page)).toHaveCount(0);
  await expect(page.getByRole('button', { name: /^Apri il player/ })).toBeFocused();

  // With reduced motion: a short fade, nothing moves.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  // WebKit tells a media query made earlier, as the one of the app, of the change in its next frame.
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(done)));
  await page.keyboard.press('Enter');
  await expect(panel(page)).toBeVisible();
  expect(await closeAndWatch(page, 'escape')).toEqual({
    shown: true,
    transform: false,
    fade: true
  });
  await expect(panel(page)).toHaveCount(0);
});
