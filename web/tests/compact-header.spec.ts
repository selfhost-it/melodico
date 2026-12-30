import type { Locator, Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { hold, longLibrary } from './long-lists';

// The bar of the pages with a long list: the whole page is one scroll area, and the bar turns compact
// once the summary has scrolled away.
test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });

const column = (page: Page) => page.locator('.content');
const bar = (page: Page) => page.locator('.list-page > .bar');
const facts = '624 album · 6.240 brani · 57 ore · 624 artisti';
const list = (page: Page) => page.getByRole('list', { name: 'Album' });
const picker = (page: Page) => page.getByRole('combobox', { name: /^Genere:/ });

async function open(page: Page, browserName: string, path = '/albums?sort=title') {
  await newUser(page, `compact-${browserName}`);
  await longLibrary(page);
  await page.goto(path);
  await expect(page.locator('[data-index="0"]').first()).toBeVisible();
}

const scrollTo = (page: Page, top: number) =>
  column(page).evaluate((el, top) => void (el.scrollTop = top), top);

/** The scroll position where the list starts right below the bar. */
const threshold = (page: Page) =>
  column(page).evaluate((el) => {
    const [bar, intro] = el.querySelector('.list-page')!.children;
    const topbar = el.querySelector(':scope > header')!;
    return (
      el.scrollTop + intro.getBoundingClientRect().bottom - bar.clientHeight - topbar.clientHeight
    );
  });

async function expectCompact(page: Page, compact: boolean) {
  if (compact && page.viewportSize()!.width > 1100)
    await expect(page.getByText(facts)).toBeVisible();
  else await expect(page.getByText(facts)).toBeHidden();
  // 22 px instead of 44, once its transition has ended.
  await expect
    .poll(() =>
      bar(page)
        .locator('h1')
        .evaluate((h1) => getComputedStyle(h1).fontSize)
    )
    .toBe(compact ? '22px' : '44px');
}

/** The element is on screen whole, below `above`: the bar, which covers what scrolls under it. */
async function expectBelow(element: Locator, above: Locator) {
  await expect(element).toBeInViewport({ ratio: 0.9 });
  const [box, top] = [(await element.boundingBox())!, (await above.boundingBox())!];
  expect(box.y).toBeGreaterThanOrEqual(top.y + top.height - 1);
}

const expectFocusBelowBar = (page: Page) =>
  expectBelow(page.locator('[data-index]:focus-within'), bar(page));

/** The window does not scroll, and one element only scrolls from top to bottom. */
async function expectOneScroll(page: Page) {
  const found = await page.evaluate(() => ({
    window: document.scrollingElement!.scrollHeight - window.innerHeight,
    boxes: [...document.querySelectorAll('.content, .content *')]
      .filter(
        (el) =>
          /auto|scroll/.test(getComputedStyle(el).overflowY) && el.scrollHeight > el.clientHeight
      )
      .map((el) => el.classList[0])
  }));
  expect(found).toEqual({ window: 0, boxes: ['content'] });
}

for (const [width, height] of [
  [1440, 900],
  [3840, 2160]
]) {
  test(`at ${width}x${height} the bar turns compact and back`, async ({ page, browserName }) => {
    if (width === 3840 && height === 2160) test.slow();
    await page.setViewportSize({ width, height });
    await open(page, browserName);
    await expectCompact(page, false);
    await expect(picker(page)).toBeInViewport();
    await expectOneScroll(page);

    // The wheel over the covers scrolls the page: more than a row of them.
    await page.mouse.move(width / 2, height - 100);
    await page.mouse.wheel(0, 900);
    await expectCompact(page, true);
    await expect(picker(page)).toBeInViewport();
    await expect(page.getByRole('button', { name: /^Ordina:/ })).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole('button', { name: 'Vista a elenco' })).toBeInViewport({ ratio: 1 });
    const topbar = (await page.getByRole('banner').boundingBox())!;
    expect((await bar(page).boundingBox())!.y).toBeCloseTo(topbar.y + topbar.height, 0);
    await expectOneScroll(page);
    await checkA11y(page);

    await page.mouse.wheel(0, -2000);
    await expectCompact(page, false);
    await expect(picker(page)).toBeInViewport();
  });
}

test('around the threshold nothing jumps and the bar turns once', async ({ page, browserName }) => {
  await open(page, browserName);
  const start = (await threshold(page)) - 60;
  const { moved, turns } = await column(page).evaluate(async (el, start) => {
    const frame = () => new Promise((r) => requestAnimationFrame(r));
    const cover = () =>
      el.querySelector('[data-index="0"]')!.getBoundingClientRect().top + el.scrollTop;
    const bar = el.querySelector('.list-page')!.children[0];
    el.scrollTop = start;
    await frame();
    const top = cover();
    let moved = 0;
    let turns = 0;
    let compact = bar.classList.contains('compact');
    for (let i = 1; i <= 30; i++) {
      el.scrollTop = start + i * 4;
      await frame();
      await frame();
      moved = Math.max(moved, Math.abs(cover() - top));
      if (bar.classList.contains('compact') !== compact) turns++;
      compact = bar.classList.contains('compact');
    }
    return { moved, turns };
  }, start);
  expect(moved).toBeLessThanOrEqual(1);
  expect(turns).toBe(1);
});

test('the genre stays available to change and clear while compact', async ({
  page,
  browserName
}) => {
  await open(page, browserName);
  await scrollTo(page, 1200);
  await expectCompact(page, true);
  await picker(page).press('Enter');
  await page.keyboard.press('j');
  await page.keyboard.press('Enter');
  await expect(list(page).getByRole('listitem').first()).toHaveAttribute('aria-setsize', '52');
  await expect(picker(page)).toHaveAccessibleName('Genere: Jazz 52');
  await expect(picker(page)).toBeFocused();
  await expectCompact(page, true);
  await expectBelow(page.locator('[data-index="0"]'), bar(page));
  await checkA11y(page);
  await page.setViewportSize({ width: 1024, height: 768 });
  await scrollTo(page, 1200);
  await expect(picker(page)).toBeInViewport({ ratio: 1 });
  await picker(page).click();
  await page.getByRole('option', { name: 'Tutti 624' }).click();
  await expect(page).toHaveURL(/\?sort=title$/);
  await expect(picker(page)).toHaveAccessibleName('Genere: Tutti');
  await expect(list(page).getByRole('listitem').first()).toHaveAttribute('aria-setsize', '624');
  await expectBelow(page.locator('[data-index="0"]'), bar(page));
});

for (const view of ['grid', 'list']) {
  test(`a letter and the keys move below the bar, view ${view}`, async ({ page, browserName }) => {
    await open(page, browserName, `/albums?sort=title&view=${view}`);
    const index = page.getByRole('navigation', { name: 'Indice alfabetico' });
    await index.getByRole('button', { name: 'T', exact: true }).click();
    const focused = page.locator('[data-index]:focus-within');
    await expect(focused).toHaveAttribute('data-index', String(19 * 24));
    await expectCompact(page, true);
    await expectFocusBelowBar(page);
    await expect(index).toBeInViewport({ ratio: 1 });
    if (view === 'list') {
      const header = page.getByRole('columnheader', { name: 'Durata' });
      await expect(header).toBeInViewport({ ratio: 1 });
      const [head, top] = [(await header.boundingBox())!, (await bar(page).boundingBox())!];
      expect(head.y).toBeGreaterThanOrEqual(top.y + top.height - 1);
      expect((await focused.boundingBox())!.y).toBeGreaterThanOrEqual(head.y + head.height - 1);
      await checkA11y(page);
    }

    // Home shows the whole header again, Page Down and the arrows turn it compact.
    await page.keyboard.press('Home');
    await expect(focused).toHaveAttribute('data-index', '0');
    await expectCompact(page, false);
    for (const key of ['PageDown', 'PageDown', 'ArrowDown', 'ArrowDown', 'ArrowUp']) {
      const before = await focused.getAttribute('data-index');
      await page.keyboard.press(key);
      await expect(focused).not.toHaveAttribute('data-index', before!);
      await expectFocusBelowBar(page);
    }
    await expectCompact(page, true);
    await expectOneScroll(page);
  });
}

for (const [width, view] of [
  [1440, 'grid'],
  [1440, 'list'],
  [390, 'grid']
] as const) {
  test(`a new sort shows the first album below the bar, view ${view} at ${width} px`, async ({
    page,
    browserName
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await open(page, browserName, `/albums?sort=title&view=${view}`);
    const answer = await hold(page, '**/api/albums?*sort=year*');
    await scrollTo(page, 3000);
    await expectCompact(page, true);
    await page.getByRole('button', { name: /^Ordina:/ }).click();
    await page.getByRole('menuitemradio', { name: 'Anno' }).click();
    await expectBelow(page.locator('.list-page [aria-busy="true"]'), bar(page));
    answer();
    const above = view === 'list' ? page.getByRole('columnheader', { name: 'Durata' }) : bar(page);
    await expectBelow(page.locator('[data-index="0"]'), above);
    await expectCompact(page, true);
  });
}

for (const [width, height] of [
  [1440, 900],
  [390, 844]
]) {
  test(`at the end of the page the bar covers nothing at ${width} px`, async ({
    page,
    browserName
  }) => {
    await page.setViewportSize({ width, height });
    await open(page, browserName);
    await scrollTo(page, 1e6);
    await expect(page.locator('[data-index="623"]')).toBeInViewport({ ratio: 1 });
    await expectBelow(page.getByRole('navigation', { name: 'Indice alfabetico' }), bar(page));

    // Two albums, less high than the index: the page ends with the first one right below the bar.
    await longLibrary(page, 2);
    await page.goto('/albums?sort=title&view=grid');
    await expect(page.locator('[data-index]')).toHaveCount(2);
    await scrollTo(page, 1e6);
    await expectCompact(page, true);
    await expectBelow(page.locator('[data-index="0"]'), bar(page));
    await expectBelow(page.getByRole('navigation', { name: 'Indice alfabetico' }), bar(page));
  });
}

for (const [width, height, least] of [
  [844, 390, 28],
  [667, 375, 28],
  [1280, 600, 16]
]) {
  test(`at ${width}x${height} the index scrolls, its letters high enough to tap`, async ({
    page,
    browserName
  }) => {
    await page.setViewportSize({ width, height });
    await open(page, browserName);
    await scrollTo(page, 2000);
    const index = page.getByRole('navigation', { name: 'Indice alfabetico' });
    await expect(index).toBeInViewport({ ratio: 1 });
    const heights = await index
      .locator('.letter')
      .evaluateAll((letters) => letters.map((el) => el.getBoundingClientRect().height));
    expect(Math.min(...heights)).toBeGreaterThanOrEqual(least);

    await index.getByRole('button', { name: 'T', exact: true }).click();
    const focused = page.locator('[data-index]:focus-within');
    await expect(focused).toHaveAttribute('data-index', String(19 * 24));
    await checkA11y(page);

    // The keys move along the list, and the index keeps its letter in view.
    for (const [key, letter] of [
      ['Home', 'A'],
      ['End', 'Z']
    ]) {
      await page.keyboard.press(key);
      const current = index.locator('[aria-current]');
      await expect(current).toHaveText(letter);
      await expect(current).toBeInViewport({ ratio: 1 });
    }
    await expectBelow(index, bar(page));
  });
}

test('back at the top before the browser reports the scroll, the bar is whole', async ({
  page,
  browserName
}) => {
  // A busy page gets several crossings in one call: here each call waits for `deliver`.
  await page.addInitScript(() => {
    const calls: (() => number)[] = [];
    window.IntersectionObserver = class extends IntersectionObserver {
      constructor(callback: IntersectionObserverCallback, options?: IntersectionObserverInit) {
        const entries: IntersectionObserverEntry[] = [];
        super((more) => void entries.push(...more), options);
        calls.push(() => {
          const ready = entries.splice(0);
          if (ready.length) callback(ready, this);
          return ready.length;
        });
      }
    };
    Object.assign(window, { deliver: () => Math.max(...calls.map((call) => call())) });
  });
  await open(page, browserName);
  const scrollAndDeliver = (tops: number[]) =>
    column(page).evaluate(async (el, tops) => {
      const frame = () => new Promise((r) => requestAnimationFrame(r));
      for (const top of tops) {
        el.scrollTop = top;
        for (let i = 0; i < 3; i++) await frame();
      }
      return (window as unknown as { deliver: () => number }).deliver();
    }, tops);
  await scrollAndDeliver([0]);
  await expectCompact(page, false);
  expect(await scrollAndDeliver([1200, 0])).toBe(2);
  await expectCompact(page, false);
});

test('with reduced motion the bar turns compact at once', async ({ page, browserName }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await open(page, browserName);
  await scrollTo(page, 1200);
  await expect(page.getByText(facts)).toBeVisible();
  expect(await bar(page).evaluate((el) => el.getAnimations({ subtree: true }).length)).toBe(0);
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('the bar takes two rows, and the index is as high as the list on screen', async ({
    page,
    browserName
  }) => {
    await open(page, browserName);
    await expect(picker(page)).toBeVisible();
    // With every genre, a whole row of covers shows before the bar turns compact.
    await scrollTo(page, (await threshold(page)) - 20);
    await expectCompact(page, false);
    await expect(page.locator('[data-index="0"]')).toBeInViewport({ ratio: 1 });

    await scrollTo(page, 2000);
    await expectCompact(page, true);
    const { height } = (await bar(page).boundingBox())!;
    expect(height).toBeLessThanOrEqual(120);
    const index = page.getByRole('navigation', { name: 'Indice alfabetico' });
    await expect(index).toBeInViewport({ ratio: 1 });
    const top = (await page.getByRole('banner').boundingBox())!;
    expect((await index.boundingBox())!.height).toBeGreaterThan(844 - top.height - height - 65);
    const sideways = await column(page).evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(sideways).toBe(0);
    await expectOneScroll(page);
    await checkA11y(page);
  });
});

for (const view of ['grid', 'list']) {
  test(`a late summary moves the list but keeps letter jumps aligned, view ${view}`, async ({
    page,
    browserName
  }) => {
    await newUser(page, `summary-${browserName}`);
    await longLibrary(page);
    const release = await hold(page, '**/api/library/summary');
    const focused = page.locator('[data-index]:focus-within');
    const jump = async () => {
      const index = page.getByRole('navigation', { name: 'Indice alfabetico' });
      await index.getByRole('button', { name: 'T', exact: true }).click();
      await expect(focused).toHaveAttribute('data-index', String(19 * 24));
      await expectFocusBelowBar(page);
      return (await focused.boundingBox())!.y;
    };

    let before: number;
    try {
      await page.goto(`/albums?sort=title&view=${view}`);
      await expect(picker(page)).toBeVisible();
      before = await jump();
      await page.keyboard.press('Home');
      await expect(focused).toHaveAttribute('data-index', '0');
    } finally {
      release();
    }
    await expect(page.getByRole('definition').first()).toHaveText('624');
    expect(Math.abs((await jump()) - before)).toBeLessThanOrEqual(1);
    await checkA11y(page);
  });
}
