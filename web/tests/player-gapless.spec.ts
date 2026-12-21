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
