import type { Page, Route } from '@playwright/test';
import type { components } from '../src/lib/api/schema';

/** Keep unrelated server settings, including the secure context unless overridden. */
export async function providerInfo(
  page: Page,
  provider: 'openlibrary' | 'deezer',
  enabled: boolean,
  secure?: boolean
) {
  await page.route('**/api/server/info', async (route) => {
    const response = await route.fetch();
    const info: components['schemas']['ServerInfo'] = await response.json();
    if (secure !== undefined) info.secure_context = secure;
    // The Deezer fixture preserves a missing feature map on the signed-out response.
    const features =
      provider === 'deezer' && !info.features
        ? info.features
        : { ...info.features, [provider]: enabled };
    await route.fulfill({ response, json: { ...info, features } });
  });
}

/** Stand in for provider artwork with the app icon. */
export function fakeArtwork(route: Route) {
  return route.fulfill({ contentType: 'image/png', path: 'static/icon-192.png' });
}
