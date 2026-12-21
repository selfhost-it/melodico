import { devURL } from './dev';
import { expect, checkA11y } from './fixtures';
import { test, openPlayer } from './music-player';

test.use({ baseURL: devURL });

for (const [title, mode, level] of [
  ['Prima', 'track', '0.500'],
  ['Prima', 'album', '0.707'],
  ['Prima', 'off', '1.000'],
  ['Lungo', 'track', '1.000']
]) {
  test(title + ' in ' + mode + ' mode', async ({ page }) => {
    await openPlayer(page, [title], 'gain=' + mode);
    await expect(page.getByTestId('gain')).toHaveText(level);
    await expect
      .poll(async () => Number(await page.getByTestId('position').textContent()))
      .toBeGreaterThan(0);
    await checkA11y(page);
  });
}
