import type { Page, Route } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { bar, catalog, chosen } from './radio';

// The bar of the radio page: one selector per level, above the map, on the catalog of tests/radio.sql.
// Each test has a user of its own: "never heard" is per user.
test.use({ locale: 'it-IT' });

const level = (page: Page, name: string | RegExp) => bar(page).getByRole('combobox', { name });
const option = (page: Page, name: string) => page.getByRole('option', { name, exact: true });

async function expectBarAboveMap(page: Page): Promise<void> {
  const map = page.getByRole('region', { name: 'Mappa delle radio' });
  await expect(map).toBeVisible();
  const barBounds = (await bar(page).boundingBox())!;
  const mapTop = (await map.boundingBox())!.y;
  expect(barBounds.y + barBounds.height).toBeLessThanOrEqual(mapTop);
}

async function open(page: Page, name: string, url = '/radio'): Promise<void> {
  await newUser(page, name);
  await catalog(page);
  await page.goto(url);
}

test('the bar leads to a place from the keyboard, and the map and the list follow', async ({
  page,
  browserName
}) => {
  await open(page, `radio-keys-${browserName}`);
  await expectBarAboveMap(page);
  /** Opens the selector `of`, goes down to the entry `to` and takes it. */
  const take = async (of: RegExp, to: string) => {
    await level(page, of).focus();
    await page.keyboard.press('Enter');
    await expect(option(page, to)).toBeVisible();
    await expect(async () => {
      await page.keyboard.press('ArrowDown');
      await expect(option(page, to)).toHaveAttribute('data-highlighted', '', { timeout: 100 });
    }).toPass({ intervals: [50] });
    await page.keyboard.press('Enter');
    await expect(page.getByRole('listbox')).toHaveCount(0);
    await expect(level(page, of)).toBeFocused();
  };
  await level(page, /^Continente/).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('option')).toHaveText([
    /^\s*Tutti i continenti\s*$/,
    /Europa\s+4/,
    /Nord America\s+1/,
    /Sud America\s+1/
  ]);
  await checkA11y(page);
  await page.keyboard.press('Escape');

  await take(/^Continente/, 'Sud America 1');
  await expect(page.getByRole('region', { name: '1 stazione in Sud America' })).toBeVisible();
  await take(/^Paese in Sud America/, 'Brasile 1');
  await take(/^Luogo in Brasile/, 'Rio De Janeiro 1');
  await chosen(page, ['Sud America', 'Brasile', 'Rio De Janeiro']);
  const rio = page.getByRole('region', { name: '1 stazione in questo luogo' });
  await expect(rio.getByRole('listitem')).toHaveCount(1);
  await expect(rio).toContainText('Samba Rio');
  await expect(page.getByRole('button', { name: 'Rio De Janeiro: 1 stazione' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await checkA11y(page);
});

test('a choice clears the levels below it', async ({ page, browserName }) => {
  await open(page, `radio-levels-${browserName}`, '/radio?country=IT&place=Roma');
  await chosen(page, ['Europa', 'Italia', 'Roma']);
  await level(page, /^Paese/).click();
  await option(page, 'Francia 1').click();
  await chosen(page, ['Europa', 'Francia', 'Tutti i luoghi']);
  await expect(page.getByRole('region', { name: '1 stazione in Francia' })).toContainText(
    'Seine Info'
  );
  await level(page, /^Continente/).click();
  await option(page, 'Nord America 1').click();
  await chosen(page, ['Nord America', 'Tutti i paesi']);
  await expect(page.getByRole('button', { name: 'Stati Uniti: 1 stazione. Apri' })).toBeVisible();
  await level(page, /^Continente/).click();
  await option(page, 'Tutti i continenti').click();
  await chosen(page, ['Tutti i continenti']);
  await expect(page.getByRole('region', { name: '6 stazioni nel mondo' })).toBeVisible();
});

test('the link to a place opens it also on a fresh page', async ({ page, browserName }) => {
  await open(page, `radio-fresh-${browserName}`, '/radio?country=IT&place=Roma');
  await chosen(page, ['Europa', 'Italia', 'Roma']);
  await expect(page.getByRole('region', { name: 'Mappa delle radio' })).toBeInViewport();
  // A station without a place links to its country.
  await page.goto('/radio?country=US');
  await chosen(page, ['Nord America', 'Stati Uniti', 'Tutti i luoghi']);
  await expect(page.getByRole('region', { name: '1 stazione negli Stati Uniti' })).toBeVisible();
});

test('a slow answer for the place of a link gives way to a newer choice', async ({
  page,
  browserName
}) => {
  await newUser(page, `radio-link-${browserName}`);
  await catalog(page);
  const held: Route[] = [];
  await page.route(
    (url) => url.pathname === '/api/radio/places' && url.searchParams.has('place'),
    (route) => void held.push(route)
  );
  /** Lets the lookup `i` answer, and the page draw what it does with it. */
  const answer = async (i: number) => {
    const answered = page.waitForResponse(/\/api\/radio\/places\?country=/);
    await held[i].continue();
    await (await answered).finished();
    await page.waitForTimeout(300);
  };

  // A continent chosen on the map while the link waits for its place.
  await page.goto('/radio?country=IT&place=Roma');
  await expect.poll(() => held.length).toBe(1);
  await page.getByRole('button', { name: 'Europa: 4 stazioni. Apri' }).click();
  await answer(0);
  await chosen(page, ['Europa', 'Tutti i paesi']);

  // The Radio page of the sidebar, opened while the link waits.
  await page.goto('/radio?country=IT&place=Roma');
  await expect.poll(() => held.length).toBe(2);
  await page
    .getByRole('navigation', { name: 'Navigazione principale' })
    .getByRole('link', { name: 'Radio' })
    .click();
  await expect(page).toHaveURL('/radio');
  await answer(1);
  await chosen(page, ['Tutti i continenti']);
});

test('a full list says it is the top of a longer one', async ({ page, browserName }) => {
  await page.route('**/api/radio/stations?*', (route) =>
    route.fulfill({
      json: Array.from({ length: 60 }, (_, i) => ({
        id: `top-${i}`,
        name: `Stazione ${i}`,
        homepage: '',
        countrycode: 'IT',
        place: 'Roma',
        tags: i ? 'pop' : 'jazz',
        codec: 'MP3',
        bitrate: 128,
        custom: false
      }))
    })
  );
  // The logos of these stations are nowhere.
  await page.route('**/api/radio/stations/top-*/logo', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg"/>'
    })
  );
  await open(page, `radio-top-${browserName}`);
  const list = page.getByRole('region', { name: '6 stazioni nel mondo' });
  const top = 'Le 60 stazioni più votate tra quelle che non hai mai ascoltato';
  await expect(list.getByText(top)).toBeVisible();
  await list.getByRole('button', { name: 'Jazz' }).click();
  await expect(list.getByRole('listitem')).toHaveCount(1);
  await expect(
    list.getByText('1 delle 60 stazioni più votate tra quelle che non hai mai ascoltato')
  ).toBeVisible();
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('the bar wraps, and the menu of many places scrolls inside the window', async ({
    page,
    browserName
  }) => {
    const long = 'Comunità Montana delle Alpi Orientali e della Pianura Settentrionale';
    // The 60 places of Italy with the most stations: not Roma.
    await page.route(/\/api\/radio\/places\?country=IT$/, (route) =>
      route.fulfill({
        json: [long, ...Array.from({ length: 59 }, (_, i) => `Luogo ${i + 1}`)].map((place, i) => ({
          continent: 'EU',
          countrycode: 'IT',
          place,
          lat: 38 + (i % 8),
          long: 8 + (i % 10),
          stations: 100 - i
        }))
      })
    );
    await open(page, `radio-many-${browserName}`, '/radio?country=IT&place=Roma');
    await chosen(page, ['Europa', 'Italia', 'Roma']);
    await expectBarAboveMap(page);
    const sideways = () =>
      page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    expect(await sideways()).toBeLessThanOrEqual(0);

    await level(page, /^Luogo in Italia/).focus();
    await page.keyboard.press('Enter');
    // "Tutti i luoghi", the 60, and Roma, which has fewer stations.
    await expect(page.getByRole('option')).toHaveCount(62);
    await expect(option(page, 'Roma 2')).toHaveAttribute('aria-selected', 'true');
    const menu = page.getByRole('listbox');
    const { x, y, width, height } = (await menu.boundingBox())!;
    expect(x).toBeGreaterThanOrEqual(0);
    expect(y).toBeGreaterThanOrEqual(0);
    expect(x + width).toBeLessThanOrEqual(390);
    expect(y + height).toBeLessThanOrEqual(844);
    expect(Math.round(height)).toBeLessThanOrEqual(420);
    await page.keyboard.press('Home');
    await expect(page.getByRole('option').first()).toBeInViewport();
    await page.keyboard.press('End');
    await expect(page.getByRole('option').last()).toBeInViewport();
    // The focus stays on the selector, whose keys scroll the menu, as above: axe sees only that the
    // part that scrolls, inside the listbox, has no focus of its own.
    await checkA11y(page, ['scrollable-region-focusable']);
    await option(page, `${long} 100`).click();
    await chosen(page, ['Europa', 'Italia', long]);
    expect(await sideways()).toBeLessThanOrEqual(0);
    await checkA11y(page);
  });
});
