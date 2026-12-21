import { checkA11y, expect, serverInfo, test } from './fixtures';

test.use({ locale: 'it-IT' });

for (const [width, height, cardWidth] of [
  [1440, 900, 400],
  [2560, 1440, 480],
  [820, 1180, 400],
  [3840, 2160, 480],
  [1080, 1920, 400]
]) {
  test(`centers the card over the wall at ${width} × ${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await serverInfo(page, { oidc: { display_name: 'Authentik' } });
    await page.goto('/login');
    await expect(page.getByRole('button', { name: 'Accedi con Authentik' })).toBeVisible();

    const card = page.getByRole('main');
    await expect(card).toHaveCSS('width', `${cardWidth}px`);
    await expect(card).toHaveCSS('padding', '40px');
    await expect(card).toHaveCSS('border-radius', '28px');
    await expect(card).toHaveCSS('background-color', 'rgba(17, 17, 23, 0.86)');
    await expect(card).toHaveCSS('backdrop-filter', 'blur(18px)');
    const bounds = (await card.boundingBox())!;
    expect(Math.abs(bounds.x + bounds.width / 2 - width / 2)).toBeLessThanOrEqual(2);
    expect(Math.abs(bounds.y + bounds.height / 2 - height / 2)).toBeLessThanOrEqual(2);
    await expect(page.getByRole('img', { name: 'melodico' })).toHaveCSS('width', '168px');
    await expect(page.getByRole('heading', { level: 1 })).toHaveCSS('font-size', '40px');

    const wall = page.locator('.wall');
    await expect(wall).toHaveCSS('position', 'fixed');
    await expect(wall.locator('.covers')).toHaveCSS('opacity', '0.5');
    const lastCover = wall.locator('.cover').last();
    await expect
      .poll(() =>
        lastCover.evaluate((element) => {
          const cover = element as HTMLElement;
          return cover.offsetTop + cover.offsetHeight;
        })
      )
      .toBeGreaterThanOrEqual(height + 280);
    await checkA11y(page);
  });
}

test('puts the phone sheet below the cover band and scrolls the page', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/login');
  const band = page.locator('.wall');
  await expect(band).toHaveCSS('height', '200px');
  expect((await band.boundingBox())?.y).toBe(0);
  const sheet = page.getByRole('main');
  expect((await sheet.boundingBox())?.y).toBe(120);
  await expect(sheet).toHaveCSS('width', '390px');
  await expect(sheet).toHaveCSS('padding', '28px 28px 32px');
  await expect(sheet).toHaveCSS('border-top-left-radius', '28px');
  await expect(sheet).toHaveCSS('border-bottom-left-radius', '0px');
  await expect(sheet).toHaveCSS('background-color', 'rgb(17, 17, 23)');
  await expect(sheet).toHaveCSS('backdrop-filter', 'none');
  await expect(sheet).toHaveCSS('overflow-y', 'visible');
  await expect(page.getByRole('heading', { level: 1 })).toHaveCSS('font-size', '34px');
  await checkA11y(page);

  await page.setViewportSize({ width: 390, height: 500 });
  await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
  expect(await sheet.evaluate((main) => main.scrollTop)).toBe(0);
});

test('stops the drifting covers for reduced motion', async ({ page }) => {
  await page.goto('/login');
  const covers = page.locator('.wall .covers');
  await expect(covers).toHaveCSS('animation-name', /drift/);
  await expect(covers).toHaveCSS('animation-duration', '40s');
  await expect(covers).toHaveCSS('animation-direction', 'alternate');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(covers).toHaveCSS('animation-name', 'none');
  await checkA11y(page);
});

for (const [width, height, wallHeight] of [
  [3840, 2160, 2160],
  [1080, 1920, 1920],
  [600, 1024, 200]
]) {
  test(`covers the corners of the wall at ${width} × ${height} throughout the drift`, async ({
    page
  }) => {
    await page.setViewportSize({ width, height });
    await page.goto('/login');
    const covers = page.locator('.wall .covers');
    await expect(covers.locator('.cover').first()).toBeVisible();

    const checkCorners = (time: number | null) =>
      covers.evaluate(
        (grid, { wallHeight, time }) => {
          if (time !== null) {
            const drift = grid.getAnimations()[0];
            drift.pause();
            drift.currentTime = time;
          }
          return [1, innerWidth - 2].every((x) =>
            [1, wallHeight - 2].every((y) => {
              if (!document.elementsFromPoint(x, y).includes(grid)) return false;
              // A corner can land in a gap or on a rounded tile edge. Sample just inside it.
              const dx = x === 1 ? 1 : -1;
              const dy = y === 1 ? 1 : -1;
              const offsets = [0, 10, 20, 30, 40];
              return offsets.some((i) =>
                offsets.some((j) =>
                  document
                    .elementsFromPoint(x + dx * i, y + dy * j)
                    .some((element) => grid.contains(element) && element.matches('.cover'))
                )
              );
            })
          );
        },
        { wallHeight, time }
      );

    for (const time of [0, 20_000, 40_000]) {
      expect(await checkCorners(time), `corners at ${time} ms`).toBe(true);
    }
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await expect(covers).toHaveCSS('animation-name', 'none');
    expect(await checkCorners(null), 'corners with reduced motion').toBe(true);
  });
}

test('loads public server info and draws the wall without library requests', async ({ page }) => {
  const calls = new Set<string>();
  page.on('request', (request) => {
    const path = new URL(request.url()).pathname;
    if (/^\/(api|rest)\//.test(path)) calls.add(`${request.method()} ${path}`);
  });
  await page.goto('/login');
  await expect(page.locator('.version')).toBeVisible();
  await expect(page.locator('.wall .cover').first()).toBeVisible();
  await expect(page.locator('.wall img, .wall svg')).toHaveCount(0);
  await expect(page.getByRole('img', { name: 'melodico' })).toHaveCount(1);
  await checkA11y(page);
  expect([...calls]).toEqual(['GET /api/server/info']);
});
