import type { Page } from '@playwright/test';
import { expect, signIn, test } from './fixtures';

// The installable app: the manifest and its icons, only in a secure context.
test.use({ locale: 'it-IT' });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

/** Answers /api/server/info as a server with an https public_url; the browser sees 127.0.0.1 as secure. */
async function secure(page: Page) {
  await page.route('**/api/server/info', (route) =>
    route.fulfill({
      json: { secure_context: true, oidc: null, transcoding: true, public_url: null }
    })
  );
}

/** The "WIDTHxHEIGHT" of a PNG, from its IHDR chunk. */
function pngSize(png: Uint8Array): string {
  const view = new DataView(png.buffer, png.byteOffset);
  return `${view.getUint32(16)}x${view.getUint32(20)}`;
}

test('plain HTTP links no manifest', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByText('Connessione non protetta', { exact: false })).toBeVisible();
  await expect(page.locator('link[rel="manifest"]')).toHaveCount(0);
});

test('a secure context links the manifest, and every icon is there', async ({ page }) => {
  await secure(page);
  await page.goto('/');
  await expect(page.locator('link[rel="manifest"]')).toHaveAttribute(
    'href',
    '/manifest.webmanifest'
  );
  const answer = await page.request.get('/manifest.webmanifest');
  expect(answer.headers()['content-type']).toContain('application/manifest+json');
  const manifest = await answer.json();
  expect(manifest).toMatchObject({
    name: 'melodico',
    start_url: '/',
    display: 'standalone',
    theme_color: '#0B0B0F',
    background_color: '#0B0B0F'
  });
  const icons: { src: string; sizes: string; type: string; purpose: string }[] = manifest.icons;
  expect(icons.map((i) => `${i.sizes} ${i.purpose}`)).toEqual([
    '192x192 any',
    '512x512 any',
    '512x512 maskable',
    'any any'
  ]);
  const files = [...icons, { src: '/apple-touch-icon.png', sizes: '180x180', type: 'image/png' }];
  for (const icon of files) {
    const file = await page.request.get(icon.src);
    expect(file.status(), icon.src).toBe(200);
    expect(file.headers()['content-type'], icon.src).toBe(icon.type);
    if (icon.type === 'image/png') expect(pngSize(await file.body()), icon.src).toBe(icon.sizes);
  }
});

test('Chromium can install the app', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'only Chromium tells whether it can install a page');
  await secure(page);
  await page.goto('/');
  await expect(page.locator('link[rel="manifest"]')).toHaveCount(1);
  const cdp = await page.context().newCDPSession(page);
  // The validator of the manifest, then the install criteria that Lighthouse checks.
  await expect.poll(async () => (await cdp.send('Page.getAppManifest')).errors).toEqual([]);
  await expect
    .poll(async () => {
      const { installabilityErrors } = await cdp.send('Page.getInstallabilityErrors');
      return installabilityErrors.map((e) => e.errorId);
    })
    .toEqual([]);
});
