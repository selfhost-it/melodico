import { mute, newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { progress } from './home-books';

test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });

test('the audiobook panel previews the first book and follows the pointer', async ({ page }) => {
  await newUser(page, 'books-panel');
  const book = await progress(page, 'The Lighthouse', 6000);
  await progress(page, 'Crossing', 'end');
  await page.goto('/');
  const section = page.getByRole('region', { name: 'Audiolibri', exact: true });
  const links = section.getByRole('listitem').getByRole('link');
  await expect(links).toHaveCount(3);
  await expect(links.nth(0)).toContainText('The Lighthouse');
  await expect(links.nth(0).locator('.ring')).toHaveText('25');
  await expect(links.nth(1)).toHaveAccessibleName(/The Open Road.*Da iniziare/);
  await expect(links.nth(2)).toHaveAccessibleName(/Crossing.*Finito/);
  await expect(section.getByRole('link', { name: 'Vedi tutti' })).toHaveAttribute(
    'href',
    '/audiobooks'
  );
  const shown = section.locator('.panel:not([inert])');
  await expect(shown).toContainText('Continua ad ascoltare');
  await expect(shown).toContainText('Capitolo 7 di 24');
  await expect(shown).toContainText('25%');
  await expect(shown.getByRole('link', { name: 'Capitoli' })).toHaveAttribute(
    'href',
    '/audiobooks/' + book.id
  );
  await expect(shown).toHaveCSS('transition-delay', '0.05s, 0.05s');
  await checkA11y(page);

  await links.nth(1).hover();
  await expect(shown.getByRole('heading', { name: 'The Open Road' })).toBeVisible();
  await expect(shown).toContainText('Da iniziare');
  await expect(shown.getByRole('link', { name: 'Dettagli' })).toBeVisible();
  await expect(shown).toHaveCSS('opacity', '1');
  await checkA11y(page);
});

test('arrow keys select a book and Tab reaches its play button and details', async ({
  page,
  browserName
}) => {
  await newUser(page, 'books-keys');
  await mute(page, browserName === 'firefox');
  await progress(page, 'The Lighthouse', 6000);
  await progress(page, 'Crossing', 'end');
  await page.goto('/');
  const section = page.getByRole('region', { name: 'Audiolibri', exact: true });
  const links = section.getByRole('listitem').getByRole('link');
  const shown = section.locator('.panel:not([inert])');
  await section.getByRole('link', { name: 'Vedi tutti' }).focus();
  await page.keyboard.press('Tab');
  await expect(links.first()).toBeFocused();
  await page.keyboard.press('End');
  await expect(links.last()).toBeFocused();
  await expect(shown.getByRole('heading', { name: 'Crossing' })).toBeVisible();
  await expect(shown).toContainText('Finito');
  await expect(shown).toContainText('100%');
  await checkA11y(page);
  await page.keyboard.press('ArrowUp');
  await expect(links.nth(1)).toBeFocused();
  await page.keyboard.press('Tab');
  const play = shown.getByRole('button', { name: 'Riproduci The Open Road' });
  await expect(play).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(shown.getByRole('link', { name: 'Dettagli' })).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Shift+Tab');
  await expect(links.nth(1)).toBeFocused();
  await page.keyboard.press('Home');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Tab');
  await expect(play).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(
    page.getByRole('banner').getByRole('button', { name: /^Apri il player: .+, The Open Road$/ })
  ).toBeVisible();
  await expect(shown.getByRole('button', { name: 'Metti in pausa The Open Road' })).toBeVisible();
});

test('hover keeps the focused book selected in both the list and the detail', async ({ page }) => {
  await newUser(page, 'books-focus');
  await progress(page, 'The Lighthouse', 6000);
  await progress(page, 'Crossing', 'end');
  await page.goto('/');
  const section = page.getByRole('region', { name: 'Audiolibri', exact: true });
  const links = section.getByRole('listitem').getByRole('link');
  await section.getByRole('link', { name: 'Vedi tutti' }).focus();
  await page.keyboard.press('Tab');
  await expect(links.first()).toBeFocused();
  await links.last().hover();
  await page.keyboard.press('Tab');
  const resume = section.getByRole('button', { name: 'Riprendi The Lighthouse' });
  await expect(resume).toBeFocused();
  await links.nth(1).hover();
  await expect(resume).toBeFocused();
  await checkA11y(page);
});

test('clicking play still allows another book to be previewed by mouse', async ({
  page,
  browserName
}) => {
  await newUser(page, 'books-click');
  await mute(page, browserName === 'firefox');
  await progress(page, 'The Lighthouse', 6000);
  await page.goto('/');
  const section = page.getByRole('region', { name: 'Audiolibri', exact: true });
  await section.getByRole('button', { name: 'Riprendi The Lighthouse' }).click();
  await expect(
    section.getByRole('button', { name: 'Metti in pausa The Lighthouse' })
  ).toBeVisible();
  await section.getByRole('link', { name: /The Open Road/ }).hover();
  const shown = section.locator('.panel:not([inert])');
  await expect(shown.getByRole('heading', { name: 'The Open Road' })).toBeVisible();
  await expect(shown).toHaveCSS('opacity', '1');
  await expect(shown.getByRole('link', { name: 'Dettagli' })).toBeVisible();
  await checkA11y(page);
});

test('focusing a detail cancels the pending preview of another book', async ({ page }) => {
  await page.clock.install();
  await newUser(page, 'books-timer');
  await progress(page, 'The Lighthouse', 6000);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/');
  const section = page.getByRole('region', { name: 'Audiolibri', exact: true });
  await section.locator('.books').evaluate((el) => el.scrollIntoView({ block: 'center' }));
  const row = section.getByRole('link', { name: /The Open Road/ });
  const button = section.getByRole('button', { name: 'Riprendi The Lighthouse' });
  await page.clock.pauseAt(new Date(Date.now() + 60_000));
  await row.hover();
  await page.clock.runFor(100);
  await button.focus();
  await page.clock.runFor(500);
  await page.clock.resume();
  await expect(button).toBeFocused();
  await checkA11y(page);
});

test('Enter resumes the audiobook from its detail and offers pause', async ({
  page,
  browserName
}) => {
  await newUser(page, 'books-resume');
  await mute(page, browserName === 'firefox');
  await progress(page, 'The Lighthouse', 6000);
  await page.goto('/');
  const section = page.getByRole('region', { name: 'Audiolibri', exact: true });
  await section.getByRole('link', { name: 'Vedi tutti' }).focus();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(section.getByRole('button', { name: 'Riprendi The Lighthouse' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(
    section.getByRole('button', { name: 'Metti in pausa The Lighthouse' })
  ).toBeVisible();
  await expect(
    page.getByRole('banner').getByRole('button', { name: /^Apri il player: .+, The Lighthouse$/ })
  ).toBeVisible();
  await checkA11y(page);
});

test('with no progress a phone shows the first book below the list without motion', async ({
  page
}) => {
  await page.clock.install();
  await newUser(page, 'books-first');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/');
  const section = page.getByRole('region', { name: 'Audiolibri', exact: true });
  const list = section.getByRole('list');
  await expect(list.getByRole('link')).toHaveCount(3);
  const title = await list.locator('.title').first().innerText();
  const shown = section.locator('.panel:not([inert])');
  await expect(shown.getByRole('heading')).toHaveText(title);
  await expect(shown).toHaveCSS('transition-duration', '0s');
  await section.locator('.books').evaluate((el) => el.scrollIntoView({ block: 'center' }));
  const middle = list.getByRole('link').nth(1);
  const title2 = await middle.locator('.title').innerText();
  await middle.hover();
  await expect(shown.getByRole('heading')).toHaveText(title2);
  const button = (await shown.getByRole('button').boundingBox())!;
  // Cross the last row without pausing, regardless of browser automation latency.
  await page.clock.pauseAt(new Date(Date.now() + 60_000));
  await page.mouse.move(button.x + button.width / 2, button.y + button.height / 2, { steps: 12 });
  await page.clock.runFor(500);
  await page.clock.resume();
  await expect(shown.getByRole('button')).toBeInViewport();
  await expect(shown.getByRole('heading')).toHaveText(title2);
  const top = (await list.boundingBox())!;
  const panel = (await section.locator('.detail').boundingBox())!;
  expect(panel.y).toBeGreaterThan(top.y + top.height);
  expect(Math.round(panel.height)).toBeGreaterThanOrEqual(392);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await checkA11y(page);
});

test('an empty audiobook library has neither a shelf nor a resume row', async ({ page }) => {
  await newUser(page, 'books-empty');
  const statuses = new Set<string>();
  await page.route(/\/api\/audiobooks\?/, (route) => {
    const params = new URL(route.request().url()).searchParams;
    statuses.add(params.get('status') + ':' + params.get('sort') + ':' + params.get('limit'));
    return route.fulfill({ json: { items: [], total: 0 } });
  });
  await page.goto('/');
  await expect(page.getByRole('region', { name: 'Le tue playlist' })).toBeVisible();
  await expect
    .poll(() => [...statuses].sort())
    .toEqual(['finished:recent:7', 'in_progress:recent:7', 'not_started:added:7']);
  await expect(page.getByRole('region', { name: 'Audiolibri', exact: true })).toHaveCount(0);
  await expect(page.getByRole('region', { name: 'Riprendi audiolibro' })).toHaveCount(0);
  await checkA11y(page);
});
