import type { Browser, Page } from '@playwright/test';
import type { AudiobookDetail } from '../src/lib/audiobooks/types';
import { mute, newUser, signInAs } from './accounts';
import { library, setProgress } from './audiobook-fixtures';
import { checkA11y, expect, test, withoutCoop, withoutWebAudio } from './fixtures';

// One account on two devices: the last one where the user pressed play has the book.
test.use({ locale: 'it-IT' });

const headers = { 'sec-fetch-site': 'same-origin' };
const elsewhere = 'Hai continuato il libro su un altro dispositivo: qui è in pausa.';
// The bar that stays in view once the page scrolls has the same button.
const play = (page: Page, name: string | RegExp) =>
  page
    .getByRole('region', { name: 'Audiolibro', exact: true })
    .getByRole('button', { name, exact: true });
const told = (page: Page) => page.getByRole('status').getByText(elsewhere);

/** The page of the longest synthetic book, three chapters and five minutes, for a new user. */
async function openRoad(page: Page, browserName: string) {
  const username = await newUser(page, 'book-devices');
  await mute(page, browserName === 'firefox');
  await expect.poll(async () => (await library(page)).length).toBe(3);
  const book = (await library(page)).find((b) => b.title === 'The Open Road')!;
  const path = '/audiobooks/' + book.id;
  const detail = async () =>
    (await (await page.request.get('/api' + path)).json()) as AudiobookDetail;
  const place = async () => (await detail()).book.progress!;
  /** The answer to the next save the user chose on `device`, or that it sends on its own. */
  const saved = (device: Page, automatic = false) =>
    device.waitForResponse(
      (r) =>
        r.url().endsWith(path + '/progress') &&
        r.request().postDataJSON()?.order.automatic === automatic
    );
  return { username, book, path, detail, place, saved };
}

/** Another device of `username`. */
async function otherDevice(browser: Browser, browserName: string, username: string) {
  const context = await browser.newContext({ locale: 'it-IT' });
  // The fixtures do not reach a context of its own.
  if (browserName === 'webkit') {
    await withoutCoop(context);
    await context.addInitScript(withoutWebAudio);
  }
  const page = await context.newPage();
  await mute(page, browserName === 'firefox');
  await signInAs(page, username);
  return page;
}

for (const other of ['the phone', 'a Subsonic app']) {
  test(`a page that wakes up leaves the book to ${other}, and Play goes on from there`, async ({
    page,
    browser,
    browserName
  }) => {
    const { username, path, detail, place, saved } = await openRoad(page, browserName);
    await page.clock.install();
    await page.goto(path);
    const started = saved(page);
    await play(page, 'Inizia').click();
    expect((await started).status()).toBe(200);
    // The computer sleeps: its timers stand still while the user goes on elsewhere.
    await page.clock.pauseAt(new Date(Date.now() + 5000));

    if (other === 'the phone') {
      const phone = await otherDevice(browser, browserName, username);
      await phone.goto(path);
      const chosen = saved(phone);
      await phone.locator('[data-chapter="2"]').click();
      expect((await chosen).status()).toBe(200);
      await play(phone, 'Pausa').click();
      const skipped = saved(phone);
      await phone.keyboard.press('ArrowRight');
      expect((await skipped).status()).toBe(200);
      await phone.context().close();
    } else {
      const made = await page.request.post('/api/me/app-keys', { headers, data: { name: 'App' } });
      const { key } = (await made.json()) as { key: string };
      const query = new URLSearchParams({
        f: 'json',
        v: '1.16.1',
        c: 'e2e',
        apiKey: key,
        id: 'bf-' + (await detail()).files[2].id,
        position: '40000'
      });
      const answer = await page.request.get('/rest/createBookmark?' + query);
      expect((await answer.json())['subsonic-response'].status).toBe('ok');
    }
    const last = await place();
    expect(last).toMatchObject({ chapter_idx: 2, finished: false });
    expect(last.position_ms).toBeGreaterThan(30_000);

    const late = saved(page, true);
    await page.clock.fastForward(3_600_000);
    expect((await late).status()).toBe(204);
    await expect(told(page)).toBeVisible();
    await expect(play(page, /^Riprendi · cap\./)).toBeVisible();
    expect(await place()).toEqual(last);
    await page.clock.resume();
    await checkA11y(page);

    const resumed = saved(page);
    await play(page, /^Riprendi · cap\./).click();
    const { position_ms, chapter_idx } = await (await resumed).json();
    expect({ position_ms, chapter_idx }).toEqual({ position_ms: last.position_ms, chapter_idx: 2 });
    await expect(page.locator('[data-chapter="2"]')).toHaveAttribute('aria-current', 'true');
  });
}

test('a book finished on another device stays finished until Play starts it over', async ({
  page,
  browserName
}) => {
  const { book, path, place, saved } = await openRoad(page, browserName);
  await page.goto(path);
  const started = saved(page);
  await play(page, 'Inizia').click();
  await started;
  await play(page, 'Pausa').click();
  await setProgress(page, book.id, book.duration_ms);
  await play(page, /^Riprendi · cap\./).click();
  await expect(told(page)).toBeVisible();
  await expect(play(page, 'Riascolta')).toBeVisible();
  expect(await place()).toMatchObject({ position_ms: book.duration_ms, finished: true });
  await checkA11y(page);
  const again = saved(page);
  await play(page, 'Riascolta').click();
  expect(await (await again).json()).toMatchObject({ position_ms: 0, finished: false });
});

test('the undo of a chapter is where the other device goes on, and the first one pauses', async ({
  page,
  browser,
  browserName
}) => {
  const { username, book, path, saved } = await openRoad(page, browserName);
  await setProgress(page, book.id, 100_000);
  await page.goto(path);
  const jumped = saved(page);
  await page.locator('[data-chapter="0"]').click();
  expect(await (await jumped).json()).toMatchObject({ position_ms: 0, chapter_idx: 0 });
  const undone = saved(page);
  await page.getByRole('button', { name: 'Torna', exact: true }).click();
  expect(await (await undone).json()).toMatchObject({ position_ms: 100_000, chapter_idx: 2 });

  const phone = await otherDevice(browser, browserName, username);
  await phone.goto(path);
  const resumed = saved(phone);
  await play(phone, /^Riprendi · cap\. 3/).click();
  const place = await (await resumed).json();
  expect(place.chapter_idx).toBe(2);
  expect(place.position_ms).toBeGreaterThanOrEqual(100_000);
  // Within the 15 s of its next save, in the time of the real clock.
  await expect(told(page)).toBeVisible({ timeout: 30_000 });
  await expect(play(page, /^Riprendi · cap\. 3/)).toBeVisible();
  await expect(play(phone, 'Pausa')).toBeVisible();
  await phone.context().close();
});

test('a silent book at 100 seconds restarts and saves while Pause stays visible', async ({
  page,
  browserName
}) => {
  const { book, path, saved, place } = await openRoad(page, browserName);
  await setProgress(page, book.id, 100_000);
  // Stop the real media clock once, without telling the player about a pause or error.
  // The next attempt uses the same browser audio element without interference.
  await page.addInitScript(() => {
    const Original = window.Audio;
    let stalled = false;
    window.Audio = function (src?: string) {
      const audio = new Original(src);
      audio.addEventListener('playing', () => {
        if (stalled || !audio.src.includes('/audiobooks/')) return;
        stalled = true;
        audio.addEventListener('pause', (event) => event.stopImmediatePropagation(), {
          once: true,
          capture: true
        });
        audio.pause();
        document.documentElement.dataset.bookStalled = 'true';
        audio.addEventListener(
          'playing',
          () => (document.documentElement.dataset.bookResumed = 'true'),
          { once: true }
        );
      });
      return audio;
    } as unknown as typeof Audio;
  });
  await page.goto(path);
  const started = saved(page);
  await play(page, /^Riprendi · cap\. 3/).click();
  expect(await (await started).json()).toMatchObject({ position_ms: 100_000, chapter_idx: 2 });
  await expect(page.locator('html')).toHaveAttribute('data-book-stalled', 'true');
  await expect(play(page, 'Pausa')).toBeVisible();
  expect((await place()).position_ms).toBe(100_000);
  await expect(page.locator('html')).toHaveAttribute('data-book-resumed', 'true', {
    timeout: 25_000
  });
  await expect(play(page, 'Pausa')).toBeVisible();
  await expect
    .poll(async () => (await place()).position_ms, { timeout: 20_000 })
    .toBeGreaterThan(100_000);
  expect((await place()).position_ms).toBeLessThan(125_000);
  await expect(told(page)).toBeHidden();
  await checkA11y(page);
});

test('a book that plays when a scan finds its first file again keeps its place', async ({
  page,
  browserName
}) => {
  const { path, detail, saved } = await openRoad(page, browserName);
  const { book, files, chapters, ...rest } = await detail();
  // The page opened the book before the scan, without the first of its three files.
  const lost = files[0].duration_ms;
  const short = {
    ...rest,
    book: { ...book, duration_ms: book.duration_ms - lost, chapter_count: 2 },
    files: files.slice(1),
    chapters: chapters.slice(1).map((ch, idx) => {
      return { ...ch, idx, start_ms: ch.start_ms - lost, end_ms: ch.end_ms - lost };
    })
  };
  const url = '**/api' + path;
  await page.route(url, (route) => route.fulfill({ json: short }));
  await page.goto(path);
  const started = saved(page);
  await page.locator('[data-chapter="1"]').click();
  const { start_ms } = chapters[2];
  expect(await (await started).json()).toMatchObject({ position_ms: start_ms, chapter_idx: 2 });
  await play(page, 'Pausa').click();
  const skipped = saved(page);
  await page.keyboard.press('ArrowRight');
  const { position_ms } = await (await skipped).json();
  expect(position_ms).toBeGreaterThanOrEqual(start_ms + 30_000);

  await page.unroute(url);
  await page.reload();
  const resumed = saved(page);
  await play(page, /^Riprendi · cap\. 3/).click();
  expect(await (await resumed).json()).toMatchObject({ position_ms, chapter_idx: 2 });
});
