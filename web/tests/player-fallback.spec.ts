import { devURL } from './dev';
import { checkA11y, expect, withoutWebAudio } from './fixtures';
import { openPlayer, test } from './music-player';

test.use({ baseURL: devURL });

for (const failure of ['no Web Audio', 'decode error']) {
  test('keeps streaming across the boundary with ' + failure, async ({ page }) => {
    if (failure === 'no Web Audio') await page.addInitScript(withoutWebAudio);
    else {
      await page.addInitScript(() => {
        AudioContext.prototype.decodeAudioData = async () => {
          document.documentElement.dataset.decode = 'failed';
          throw new DOMException('Unsupported codec', 'EncodingError');
        };
      });
    }
    const [first, second] = await openPlayer(page, ['Prima', 'Seconda'], 'gapless=1');
    const track = page.getByTestId('track');
    const mode = page.getByTestId('mode');
    if (failure === 'no Web Audio')
      expect(await page.evaluate(() => typeof AudioContext)).toBe('undefined');
    else await expect(page.locator('html')).toHaveAttribute('data-decode', 'failed');
    await expect(track).toHaveText(String(first));
    await expect(mode).toHaveText('element');
    await expect(track).toHaveText(String(second), { timeout: 30_000 });
    await expect(page.getByTestId('state')).toHaveText('playing');
    await expect(mode).toHaveText('element');
    await expect(page.getByTestId('seam')).toHaveText('—');
    await expect
      .poll(async () => Number(await page.getByTestId('position').textContent()))
      .toBeGreaterThan(0.25);
    await checkA11y(page);
  });
}
