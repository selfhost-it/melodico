import type { Page } from '@playwright/test';
import { devURL } from './dev';
import { checkA11y, expect, madeUsers, signIn, test } from './fixtures';
import { trackId } from './library';

// The audio engine on its development page, against the test server (tests/server.sh): the
// Vite dev server sends /api there (playwright.config.ts).
test.use({ baseURL: devURL });

type Logged = { event: string; src: string; at: number };

/**
 * Opens the player with `titles` in this order; `window.audioLog` records the events of its audio.
 * Firefox without an audio device, as on CI machines, fails a playing element with MEDIA_ERR_DECODE
 * (OnMediaSinkAudioError): there the audio is muted, so it opens none. WebKit plays into the
 * fakeaudiosink of GStreamer (flake.nix) and keeps the rule of Safari on playing without a gesture.
 */
async function open(
  page: Page,
  titles: string[],
  browserName: string,
  album?: string
): Promise<number[]> {
  const ids = await Promise.all(titles.map((title) => trackId(page, title, album)));
  await page.addInitScript((muted) => {
    const Original = window.Audio;
    const log: Logged[] = [];
    Object.assign(window, { audioLog: log });
    window.Audio = function (src?: string) {
      const audio = new Original(src);
      audio.muted = muted;
      for (const event of ['playing', 'ended']) {
        audio.addEventListener(event, () =>
          log.push({ event, src: audio.src, at: performance.now() })
        );
      }
      return audio;
    } as unknown as typeof Audio;
  }, browserName === 'firefox');
  await page.goto(`/dev/player?tracks=${ids.join(',')}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Player' })).toBeVisible();
  return ids;
}

const audioLog = (page: Page) =>
  page.evaluate(() => (window as unknown as { audioLog: Logged[] }).audioLog);

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

// A time measurement: the tag @perf runs it alone, with one worker.
test(
  'the next track starts within 300 ms of the end of the first',
  { tag: '@perf' },
  async ({ page, browserName }) => {
    const [, next] = await open(page, ['Blu', 'traccia_03_finale(1)'], browserName);
    await page.getByRole('button', { name: 'Play Blu' }).click();
    await expect(page.getByTestId('track')).toHaveText(String(next), { timeout: 15_000 });
    await expect(page.getByTestId('state')).toHaveText('playing');
    const log = await audioLog(page);
    const ended = log.find((e) => e.event === 'ended');
    const started = log.find((e) => e.event === 'playing' && e.src.includes(`/tracks/${next}/`));
    expect(ended && started).toBeTruthy();
    expect(started!.at - ended!.at).toBeLessThan(300);
    await checkA11y(page);
  }
);

test('a track pauses, resumes, seeks and gives way to the next', async ({ page, browserName }) => {
  const [long, next] = await open(page, ['Lungo', 'Blu'], browserName);
  await page.getByRole('button', { name: 'Play Lungo' }).click();
  await expect(page.getByTestId('state')).toHaveText('playing');
  await expect(page.getByTestId('duration')).toHaveText('60');
  await expect(page.getByTestId('track')).toHaveText(String(long));

  await page.getByRole('button', { name: 'Pause' }).click();
  await expect(page.getByTestId('state')).toHaveText('paused');
  const paused = await page.getByTestId('position').textContent();
  await page.waitForTimeout(500);
  await expect(page.getByTestId('position')).toHaveText(paused!);
  await page.getByRole('button', { name: 'Resume' }).click();
  await expect(page.getByTestId('state')).toHaveText('playing');

  await page.getByRole('button', { name: 'Seek to the middle' }).click();
  await expect
    .poll(async () => Number(await page.getByTestId('position').textContent()))
    .toBeGreaterThanOrEqual(30);
  expect(Number(await page.getByTestId('position').textContent())).toBeLessThan(32);

  await page.getByRole('button', { name: 'Next' }).click();
  await expect(page.getByTestId('track')).toHaveText(String(next));
  await expect(page.getByTestId('state')).toHaveText(/playing|idle/);
});

test('every format of the scan plays, transcoded where the browser cannot decode it', async ({
  page,
  browserName
}) => {
  // "Ogni formato": Chrome and Firefox decode no ALAC, AIFF, WavPack or APE.
  const album = 'Ogni formato';
  const titles = ['FLAC 16/44,1', 'FLAC 24/96', 'ALAC', 'AAC', 'MP3 CBR 320', 'MP3 VBR'];
  titles.push('Opus', 'Vorbis', 'WAV', 'AIFF', 'WavPack', 'APE');
  const ids = await open(page, titles, browserName, album);
  const unplayable = page.getByText(/Brano non riproducibile|This track cannot be played/);
  for (const [i, title] of titles.entries()) {
    await page.getByRole('button', { name: `Play ${title}`, exact: true }).click();
    const played = async () =>
      (await audioLog(page)).some(
        (e) => e.event === 'playing' && e.src.includes(`/tracks/${ids[i]}/`)
      );
    await expect.poll(played, { message: title }).toBe(true);
    // At each format and without a wait: the toast of one that fails goes by itself after 6 s.
    expect(await unplayable.count(), title).toBe(0);
  }
});

test('a transcoded track seeks by opening the stream again at the offset', async ({
  page,
  browserName
}) => {
  // A listener with the 320 kbps limit gets the FLAC tone transcoded, which has no ranges.
  const listener = {
    username: `listener-${browserName}-${Date.now()}`,
    password: 'e2e-ascoltatore-sintetico'
  };
  const created = await page.request.post('/api/admin/users', {
    data: { ...listener, role: 'listener', max_quality: '320' },
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(created.status()).toBe(201);
  madeUsers.push(listener.username);
  // The page signs in as the listener in place of the admin.
  const signedIn = await page.request.post('/api/auth/login', {
    data: listener,
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(signedIn.status()).toBe(200);
  const kinds: string[] = [];
  const streams: string[] = [];
  page.on('response', (answer) => {
    if (answer.request().method() === 'HEAD') kinds.push(answer.headers()['x-melodico-stream']);
  });
  page.on('request', (request) => {
    if (request.method() === 'GET' && request.url().includes('/stream?'))
      streams.push(request.url());
  });

  await open(page, ['Lungo'], browserName);
  await page.getByRole('button', { name: 'Play Lungo' }).click();
  await expect(page.getByTestId('state')).toHaveText('playing');
  await page.getByRole('button', { name: 'Seek to the middle' }).click();
  await expect.poll(() => streams.some((url) => url.includes('offset=30.000'))).toBe(true);
  await expect(page.getByTestId('state')).toHaveText('playing');
  const position = Number(await page.getByTestId('position').textContent());
  expect(position).toBeGreaterThanOrEqual(29);
  expect(position).toBeLessThanOrEqual(31);
  expect(kinds).toHaveLength(1);
  expect(kinds[0]).not.toBe('original');
});
