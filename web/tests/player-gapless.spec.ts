import { devURL } from './dev';
import { expect, checkA11y } from './fixtures';
import { test, openPlayer } from './music-player';
test.use({ baseURL: devURL });
test('hands over to decoded audio with the same playback controls', async ({ page }) => {
  await openPlayer(page, ['Prima', 'Seconda'], 'gapless=1');
  await expect(page.getByTestId('mode')).toHaveText('buffer', { timeout: 6000 });
  const position = async () => Number(await page.getByTestId('position').textContent());
  const at = await position();
  await expect.poll(position).toBeGreaterThan(at);
  await page.getByRole('button', { name: 'Pause' }).click();
  await expect(page.getByTestId('state')).toHaveText('paused');
  await page.getByRole('button', { name: 'Seek to the middle' }).click();
  await expect(page.getByTestId('position')).toHaveText('4');
  await page.getByRole('button', { name: 'Resume' }).click();
  await expect(page.getByTestId('state')).toHaveText('playing');
  await expect.poll(position).toBeGreaterThan(4);
  await checkA11y(page);
});

test(
  'plays the first boundary on the same sample clock',
  { tag: '@perf' },
  async ({ page, browserName }) => {
    const [, second] = await openPlayer(page, ['Prima', 'Seconda'], 'gapless=1&gain=off');
    await expect(page.getByTestId('track')).toHaveText(String(second), { timeout: 13000 });
    await expect(page.getByTestId('seam')).toHaveText('0.0');
    await expect(page.getByTestId('state')).toHaveText('playing');
    await expect
      .poll(async () => Number(await page.getByTestId('position').textContent()))
      .toBeGreaterThan(0.25);
    const silence = await page.getByTestId('silence').textContent();
    test.skip(
      browserName !== 'chromium' && silence === 'unavailable',
      'AudioWorklet unavailable on this output'
    );
    expect(Number(silence)).toBeLessThan(1);
  }
);

test(
  'keeps album tracks contiguous and overlaps the following album',
  { tag: '@perf' },
  async ({ page }) => {
    const [, second, long] = await openPlayer(
      page,
      ['Prima', 'Seconda', 'Lungo'],
      'gapless=1&fade=3'
    );
    const track = page.getByTestId('track');
    await expect(track).toHaveText(String(second), { timeout: 13000 });
    await expect(page.getByTestId('seam')).toHaveText('0.0');
    await expect(track).toHaveText(String(long), { timeout: 10000 });
    await expect(page.getByTestId('seam')).toHaveText('-3000.0');
    await expect(page.getByTestId('state')).toHaveText('playing');
  }
);

test('replays the selected track after the last decoded voice finishes', async ({ page }) => {
  const ids = await openPlayer(page, ['Prima', 'Seconda'], 'gapless=1');
  const state = page.getByTestId('state');
  const track = page.getByTestId('track');
  const mode = page.getByTestId('mode');
  const position = async () => Number(await page.getByTestId('position').textContent());
  await expect(track).toHaveText(String(ids[1]), { timeout: 13000 });
  await expect(mode).toHaveText('buffer');
  await page.getByRole('button', { name: 'Seek to the middle' }).click();
  await expect(state).toHaveText('idle', { timeout: 8500 });
  await expect(mode).toHaveText('element');
  await expect(page.getByTestId('queue')).toHaveText(ids.join(','));
  expect(await position()).toBeGreaterThan(7.5);
  await page.getByRole('button', { name: 'Resume' }).click();
  await expect(state).toHaveText('playing');
  await expect(track).toHaveText(String(ids[1]));
  expect(await position()).toBeLessThan(4);
  await expect.poll(position).toBeGreaterThan(0.25);
  await checkA11y(page);
});

test('replays from a seek when the stream type arrives after the gesture', async ({ page }) => {
  // Hide the decoder's stream hint so replay must wait for a fresh HEAD.
  await page.route('**/api/tracks/*/stream?*', async (route) => {
    if (route.request().resourceType() !== 'fetch') return route.continue();
    const response = await route.fetch();
    const headers = response.headers();
    delete headers['x-melodico-stream'];
    await route.fulfill({ response, headers });
  });
  const [, second] = await openPlayer(page, ['Prima', 'Seconda'], 'gapless=1');
  const state = page.getByTestId('state');
  const position = page.getByTestId('position');
  const seek = page.getByRole('button', { name: 'Seek to the middle' });
  await expect(page.getByTestId('track')).toHaveText(String(second), { timeout: 13000 });
  await expect(page.getByTestId('mode')).toHaveText('buffer');
  await seek.click();
  await expect(state).toHaveText('idle', { timeout: 8500 });
  const gate = Promise.withResolvers<void>();
  const requests: string[] = [];
  await page.route('**/api/tracks/*/stream?*', async (route) => {
    const method = route.request().method();
    requests.push(method);
    if (method === 'HEAD') await gate.promise;
    await route.continue();
  });
  await seek.click();
  await page.getByRole('button', { name: 'Resume' }).click();
  try {
    await expect.poll(() => requests).toEqual(['HEAD']);
    await expect(state).toHaveText('loading');
    await expect(position).toHaveText('4');
  } finally {
    gate.resolve();
  }
  await expect(state).toHaveText('playing');
  await expect.poll(async () => Number(await position.textContent())).toBeGreaterThan(4);
  expect(requests[1]).toBe('GET');
  await checkA11y(page);
});
