import type { Browser, Page } from '@playwright/test';
import { mute, newUser, password } from './accounts';
import { devURL } from './dev';
import { checkA11y, expect, test, withoutWebAudio } from './fixtures';
import { trackId } from './library';

// The queue kept on the server: what one browser plays, another finds again, paused at the
// same point. The development page of the player (?sync) against the test server (tests/server.sh).
test.use({ baseURL: devURL });

/**
 * Another browser, signed in as `username`. Firefox without an audio device plays muted (player.spec.ts),
 * and WebKit without Web Audio, as the pages of the fixtures (withoutWebAudio).
 */
async function otherBrowser(
  browser: Browser,
  username: string,
  browserName: string
): Promise<Page> {
  const context = await browser.newContext({ baseURL: devURL });
  if (browserName === 'webkit') await context.addInitScript(withoutWebAudio);
  const page = await context.newPage();
  await mute(page, browserName === 'firefox');
  const answer = await page.request.post('/api/auth/login', {
    data: { username, password },
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(answer.status()).toBe(200);
  return page;
}

test('the queue saved in one browser comes back paused in another', async ({
  page,
  browser,
  browserName
}) => {
  const username = await newUser(page, `queue-${browserName}`);
  await mute(page, browserName === 'firefox');
  const ids = await Promise.all(['Lungo', 'Blu'].map((title) => trackId(page, title)));
  await page.goto(`/dev/player?sync&tracks=${ids.join(',')}`);
  await page.getByRole('button', { name: 'Play Lungo' }).click();
  await expect(page.getByTestId('state')).toHaveText('playing');
  await page.getByRole('button', { name: 'Seek to the middle' }).click();
  await expect
    .poll(async () => Number(await page.getByTestId('position').textContent()))
    .toBeGreaterThanOrEqual(30);
  const saved = page.waitForResponse(
    (answer) => answer.url().endsWith('/api/me/queue') && answer.request().method() === 'PUT'
  );
  await page.getByRole('button', { name: 'Pause' }).click();
  expect((await saved).status()).toBe(204);
  const position = Number(await page.getByTestId('position').textContent());

  const other = await otherBrowser(browser, username, browserName);
  await other.goto('/dev/player?sync');
  await expect(other.getByTestId('queue')).toHaveText(ids.join(','));
  await expect(other.getByTestId('track')).toHaveText(String(ids[0]));
  await expect(other.getByTestId('state')).toHaveText('paused');
  expect(Number(await other.getByTestId('position').textContent())).toBeCloseTo(position, 0);
  await checkA11y(other);
  await other.getByRole('button', { name: 'Resume' }).click();
  await expect(other.getByTestId('state')).toHaveText('playing');
  // WebKit can report the time 0 while the stream loads, before it moves to the saved position.
  await expect
    .poll(async () => Number(await other.getByTestId('position').textContent()))
    .toBeGreaterThanOrEqual(Math.floor(position));
  await other.context().close();
});
