import type { Locator } from '@playwright/test';
import { contrast, over, parseColor } from '../src/lib/styles/contrast';
import { newUser } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';

test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });

test('recent albums keep dates, separate play controls and permitted actions', async ({ page }) => {
  await signIn(page);
  await albumId(page, 'Ospiti');
  // Other tests rescan the shared library. Keep its real albums and control only the last scan count.
  let newAlbums = 5;
  await page.route(/\/api\/me\/home\?/, async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    json.welcome.new_albums = newAlbums;
    await route.fulfill({ response, json });
  });
  let scans = 0;
  await page.route('**/api/library/scan', (route) => {
    if (route.request().method() !== 'POST') return route.continue();
    scans++;
    return route.fulfill({ status: 202, json: { id: 99 } });
  });
  await page.goto('/');
  const added = page.getByRole('region', { name: 'Aggiunti di recente' });
  const cards = added.getByRole('listitem');
  await expect(cards).toHaveCount(7);
  const large = cards.first();
  await expect(large.getByRole('link')).toHaveAccessibleName(/Album · Nuovo · aggiunto .+/i);
  await expect(large).toHaveCSS('width', '380px');
  const small = cards.nth(1);
  const a = (await large.boundingBox())!;
  const b = (await small.boundingBox())!;
  expect(Math.round(b.x - a.x)).toBe(396);
  expect(Math.abs(b.height * 3 + 32 - a.height)).toBeLessThan(1);
  for (let i = 1; i <= 4; i++) {
    await expect(cards.nth(i).getByRole('link')).toHaveAccessibleName(
      /Album · Nuovo .+aggiunto .+/i
    );
  }
  await large.getByRole('button').focus();
  await page.keyboard.press('Tab');
  await expect(small.getByRole('link')).toBeFocused();
  const play = small.getByRole('button');
  const title = await small.locator('.title').innerText();
  await expect(play).toHaveAccessibleName('Riproduci ' + title);
  await expect(small.locator('.control')).toHaveCSS('opacity', '1');
  const all = cards.nth(5).getByRole('link', { name: /Tutti gli aggiunti/ });
  await expect(all).toHaveAttribute('href', '/albums');
  await expect(all).not.toHaveAccessibleName(/Nuovo/i);
  await added.getByRole('button', { name: /Cerca album nuovi/ }).click();
  await expect(page.getByText('Scansione avviata.').first()).toBeVisible();
  expect(scans).toBe(1);
  await checkA11y(page);

  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(small.locator('.card')).toHaveCSS('transition-duration', '0s');
  for (const [width, height] of [
    [1024, 768],
    [390, 844]
  ]) {
    await page.setViewportSize({ width, height });
    const first = (await large.boundingBox())!;
    const next = (await small.boundingBox())!;
    expect(next.y).toBeGreaterThan(first.y + first.height);
    expect(next.width).toBe(first.width);
    expect(next.height).toBe(126);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      width
    );
  }
  await checkA11y(page);

  // A scan with no additions leaves the recent albums in place without the badge.
  newAlbums = 0;
  await page.reload();
  await expect(cards).toHaveCount(7);
  await expect(added.getByRole('link', { name: /Album · Nuovo/i })).toHaveCount(0);
});

test('white covers keep muted text readable on album and playlist mix cards', async ({ page }) => {
  await signIn(page);
  await page.setViewportSize({ width: 1024, height: 768 });
  const white = { dominant_color: '#ffffff', ambient_color: '#6b6b6b' };
  await page.route(/\/api\/me\/mixes\?/, (route) =>
    route.fulfill({
      json: [
        { kind: 'unplayed', track_count: 4, covers: [] },
        { kind: 'five_stars', track_count: 1, covers: [{ album_id: 1, ...white }] }
      ]
    })
  );
  await page.route(/\/api\/me\/home\?/, async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    Object.assign(json.recently_added[1], white);
    await route.fulfill({ response, json });
  });
  await page.goto('/');
  const added = page.getByRole('region', { name: 'Aggiunti di recente' });
  await checkCardContrast(added.getByRole('listitem').nth(1).locator('.card'));
  const playlists = page.getByRole('region', { name: 'Le tue playlist' });
  await checkCardContrast(playlists.locator('.card').filter({ hasText: 'Solo 5 stelle' }));
  await checkA11y(page);
});

async function checkCardContrast(card: Locator) {
  const colors = await card.evaluate((el) => {
    const style = getComputedStyle(el);
    return {
      tint: style.getPropertyValue('--tint'),
      surface: style.getPropertyValue('--surface-raised'),
      text: getComputedStyle(el.querySelector('.kind')!).color
    };
  });
  // Even the strongest end of the gradient must pass, regardless of the text position.
  const background = over({ ...parseColor(colors.tint), a: 0.3 }, parseColor(colors.surface));
  expect(colors.tint.trim()).toBe('#6b6b6b');
  expect(contrast(parseColor(colors.text), background)).toBeGreaterThanOrEqual(4.5);
}

test('with no recent albums only the two actions remain', async ({ page }) => {
  await signIn(page);
  await page.route(/\/api\/me\/home\?/, async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, json: { ...(await response.json()), recently_added: [] } });
  });
  await page.goto('/');
  const added = page.getByRole('region', { name: 'Aggiunti di recente' });
  await expect(added.getByRole('listitem')).toHaveCount(2);
  await expect(added.getByRole('link', { name: /Tutti gli aggiunti/ })).toBeVisible();
  await expect(added.getByRole('button', { name: /Cerca album nuovi/ })).toBeVisible();
  await checkA11y(page);
});

test('the first playlist replaces the large creation link and smart playlists are labelled', async ({
  page
}) => {
  await newUser(page, 'home-lists');
  await page.goto('/');
  const lists = page.getByRole('region', { name: 'Le tue playlist' });
  const cards = lists.getByRole('listitem');
  await expect(cards.first().getByRole('link', { name: /Nuova playlist/ })).toBeVisible();
  await expect(cards.first()).toHaveCSS('width', '380px');
  await expect(page.getByRole('button', { name: /Cerca album nuovi/ })).toHaveCount(0);
  await checkA11y(page);
  const headers = { 'sec-fetch-site': 'same-origin' };
  for (const data of [
    {
      name: 'More stars',
      smart: {
        v: 1,
        match: 'all',
        rules: [{ field: 'rating', op: 'gte', value: 4 }],
        order: 'rating',
        limit: 50
      }
    },
    { name: 'Road trip' }
  ]) {
    const made = await page.request.post('/api/playlists', { headers, data });
    expect(made.status()).toBe(201);
  }
  await page.reload();
  await expect(cards.first().getByRole('link', { name: /Road trip/ })).toBeVisible();
  await expect(cards.nth(1).getByRole('link')).toHaveAccessibleName(
    /Playlist · Smart.*More stars/i
  );
  await expect(cards.last().getByRole('link', { name: /Nuova playlist/ })).toBeVisible();
  await checkA11y(page);
});

test('listeners have neither creation nor scanning actions', async ({ page }) => {
  await newUser(page, 'home-listener', 'listener');
  await page.goto('/');
  const lists = page.getByRole('region', { name: 'Le tue playlist' });
  await expect(lists).toContainText('Ancora nessuna playlist');
  await expect(lists.getByRole('link', { name: /Nuova playlist/ })).toHaveCount(0);
  await expect(page.getByRole('button', { name: /Cerca album nuovi/ })).toHaveCount(0);
  await checkA11y(page);
});
