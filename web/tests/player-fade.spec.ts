import { devURL } from './dev';
import { expect } from './fixtures';
import { test, openPlayer } from './music-player';

test.use({ baseURL: devURL });

type Entry = { id: number; event: string; time: number };
test(
  'only overlaps different albums at their natural boundary',
  { tag: '@perf' },
  async ({ page }) => {
    await page.addInitScript(() => {
      const Audio = window.Audio;
      const log: Entry[] = [];
      Object.assign(window, { audioLog: log });
      window.Audio = function () {
        const audio = new Audio();
        for (const event of ['playing', 'ended']) {
          audio.addEventListener(event, () => {
            const id = Number(audio.src.split('/tracks/')[1]?.split('/')[0]);
            log.push({ id, event, time: performance.now() });
          });
        }
        return audio;
      } as unknown as typeof Audio;
    });
    const [long, first, second] = await openPlayer(page, ['Lungo', 'Prima', 'Seconda'], 'fade=3');
    await page.getByRole('button', { name: 'Seek near the end' }).click();
    await expect(page.getByTestId('track')).toHaveText(String(second), { timeout: 30_000 });
    await expect(page.getByTestId('state')).toHaveText('playing');
    const log = await page.evaluate(() => (window as unknown as { audioLog: Entry[] }).audioLog);
    const time = (id: number, event: string) => {
      const match = log.find((e) => e.id === id && e.event === event);
      expect(match, `Missing ${event} for track ${id} in ${JSON.stringify(log)}`).toBeDefined();
      return match!.time;
    };
    const overlap = time(long, 'ended') - time(first, 'playing');
    expect(overlap).toBeGreaterThanOrEqual(2500);
    expect(overlap).toBeLessThanOrEqual(3600);
    expect(time(first, 'ended')).toBeLessThanOrEqual(time(second, 'playing'));
  }
);

test('Next switches tracks immediately', async ({ page }) => {
  const [, first] = await openPlayer(page, ['Lungo', 'Prima'], 'fade=3');
  await page.getByRole('button', { name: 'Next' }).click();
  await expect(page.getByTestId('track')).toHaveText(String(first), { timeout: 1000 });
  await expect(page.getByTestId('state')).toHaveText('playing');
});
