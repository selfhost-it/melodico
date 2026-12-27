import type { Browser, Page } from '@playwright/test';
import { mute, newUser, password, type Queue } from './accounts';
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

test('the queue saved in one browser comes back paused in another, in its shuffled order', async ({
  page,
  browser,
  browserName
}) => {
  const username = await newUser(page, `queue-${browserName}`);
  await mute(page, browserName === 'firefox');
  // Each draw of the shuffle gives 0.5: the tracks after the first change places.
  await page.addInitScript(() => {
    Math.random = () => 0.5;
  });
  const titles = ['Lungo', 'Blu', 'Sponda', 'traccia_03_finale(1)'];
  const ids = await Promise.all(titles.map((title) => trackId(page, title)));
  await page.goto(`/dev/player?sync&tracks=${ids.join(',')}`);
  await page.getByRole('button', { name: 'Play Lungo' }).click();
  await expect(page.getByTestId('state')).toHaveText('playing');
  await page.getByRole('button', { name: 'Shuffle' }).click();
  await page.getByRole('button', { name: 'Seek to the middle' }).click();
  await expect
    .poll(async () => Number(await page.getByTestId('position').textContent()))
    .toBeGreaterThanOrEqual(30);
  const saved = page.waitForResponse(
    (answer) =>
      answer.url().endsWith('/api/me/queue') &&
      answer.request().method() === 'PUT' &&
      answer.request().postDataJSON().automatic
  );
  await page.getByRole('button', { name: 'Pause' }).click();
  expect((await saved).status()).toBe(204);
  const { track_ids } = (await saved).request().postDataJSON() as Queue;
  expect(track_ids).not.toEqual(ids);
  expect(track_ids.toSorted()).toEqual(ids.toSorted());
  const position = Number(await page.getByTestId('position').textContent());

  const other = await otherBrowser(browser, username, browserName);
  await other.goto('/dev/player?sync');
  await expect(other.getByTestId('queue')).toHaveText(track_ids.join(','));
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

test('a page that wakes up leaves the queue of the other device as it is, until Play there', async ({
  page,
  browser,
  browserName
}) => {
  const username = await newUser(page, `queue-wake-${browserName}`);
  await mute(page, browserName === 'firefox');
  const [long, blue] = await Promise.all(['Lungo', 'Blu'].map((title) => trackId(page, title)));
  const saved = (device: Page) =>
    device.waitForResponse(
      (answer) => answer.url().endsWith('/api/me/queue') && answer.request().method() === 'PUT'
    );
  const kept = async () => {
    const answer = await page.request.get('/api/me/queue');
    const { tracks } = (await answer.json()) as { tracks: { id: number }[] };
    return tracks.map((t) => t.id);
  };
  await page.clock.install();
  await page.goto(`/dev/player?sync&tracks=${long}`);
  const played = saved(page);
  await page.getByRole('button', { name: 'Play Lungo' }).click();
  const initial = (await played).request().postDataJSON();
  expect(await kept()).toEqual([long]);
  // The computer sleeps, and the user goes on with another queue.
  await page.clock.pauseAt(new Date(Date.now() + 5000));
  const other = await otherBrowser(browser, username, browserName);
  await other.goto(`/dev/player?sync&tracks=${blue},${long}`);
  const changed = saved(other);
  await other.getByRole('button', { name: 'Play Blu' }).click();
  await changed;
  expect(await kept()).toEqual([blue, long]);

  await page.clock.fastForward(3_600_000);
  const paused = saved(page);
  await page.getByRole('button', { name: 'Pause' }).click();
  const late = (await paused).request().postDataJSON();
  expect(late.automatic).toBe(true);
  expect(await kept()).toEqual([blue, long]);
  await page.clock.resume();
  const resumed = saved(page);
  await page.getByRole('button', { name: 'Resume' }).click();
  await resumed;
  expect(await kept()).toEqual([long]);
  // The old automatic save must also yield to a new choice on the very same page.
  const chosen = saved(page);
  await page.getByRole('button', { name: 'Seek to the middle' }).click();
  const point = (await chosen).request().postDataJSON().position_ms;
  expect(point).not.toBe(late.position_ms);
  for (const data of [late, initial]) {
    const replay = await page.request.post('/api/me/queue', {
      headers: { 'sec-fetch-site': 'same-origin' },
      data
    });
    expect(replay.status()).toBe(204);
    expect((await (await page.request.get('/api/me/queue')).json()).position_ms).toBe(point);
  }
  await checkA11y(page);
  await other.context().close();
});
