import type { Locator, Page } from '@playwright/test';
import type { Audiobook } from '../src/lib/audiobooks/types';
import { mute, newUser } from './accounts';
import { expect } from './fixtures';

export const bookView = { locale: 'it-IT', viewport: { width: 1440, height: 900 } };

export async function setProgress(page: Page, id: number, position: number) {
  const saved = await page.request.put('/api/audiobooks/' + id + '/progress', {
    headers: { 'sec-fetch-site': 'same-origin' },
    data: { position_ms: position }
  });
  expect(saved.ok()).toBe(true);
}

export async function lighthouse(
  page: Page,
  position?: number,
  role: 'listener' | 'user' = 'user'
) {
  await newUser(page, 'book-page', role);
  const books = async () =>
    (await (await page.request.get('/api/audiobooks?q=Lighthouse')).json()).items as Audiobook[];
  await expect.poll(async () => (await books()).length).toBe(1);
  const { id } = (await books())[0];
  const path = '/audiobooks/' + id;
  if (position !== undefined) await setProgress(page, id, position);
  await page.goto(path);
  const hero = page.getByRole('region', { name: 'Audiolibro', exact: true });
  await expect(hero.getByRole('heading', { name: 'The Lighthouse' })).toBeVisible();
  return { hero, path };
}

export const titles = (slot: Locator) => slot.locator('a[href*="/audiobooks/"]:not([aria-hidden])');
export const grid = (page: Page) => page.getByRole('list', { name: 'Audiolibri' });
export const filters = (page: Page) => page.getByRole('group', { name: 'Filtra per stato' });

export async function library(page: Page) {
  const response = await page.request.get('/api/audiobooks');
  return (await response.json()).items as Audiobook[];
}

export async function startList(page: Page, browser: string, role: 'user' | 'listener' = 'user') {
  await newUser(page, 'books-list', role);
  await mute(page, browser === 'firefox');
  await expect.poll(async () => (await library(page)).length).toBe(3);
  const items = await library(page);
  const book = items.find((b) => b.title === 'The Lighthouse')!;
  await setProgress(page, book.id, 5200);
  return items;
}

type BookWindow = Window & {
  bookAudio?: HTMLAudioElement;
  heard?: number;
  resumed?: number;
};

/** Record the last time the browser reported before the cut and the first sound after it. */
export async function watchBookAudio(page: Page) {
  await page.addInitScript(() => {
    const state = window as BookWindow;
    const Original = window.Audio;
    window.Audio = function (src?: string) {
      const audio = new Original(src);
      audio.addEventListener('playing', () => {
        if (audio.src.includes('/audiobooks/')) state.bookAudio = audio;
      });
      audio.addEventListener('timeupdate', () => {
        if (state.bookAudio === audio && !audio.error && !audio.seeking)
          state.heard = Math.max(state.heard ?? 0, audio.currentTime);
      });
      return audio;
    } as unknown as typeof Audio;
  });
  const read = () =>
    page.evaluate(() => {
      const { bookAudio, heard, resumed } = window as BookWindow;
      return { time: bookAudio?.currentTime ?? 0, src: bookAudio?.src, heard: heard ?? 0, resumed };
    });
  const arm = async (transcoded: boolean) => {
    await expect.poll(async () => (await read()).src, { timeout: 40_000 }).toBe('');
    const before = await page.evaluate((transcoded) => {
      const state = window as BookWindow;
      const audio = state.bookAudio!;
      audio.addEventListener(
        'playing',
        () => {
          state.resumed = transcoded
            ? Number(new URL(audio.src).searchParams.get('offset'))
            : audio.currentTime;
        },
        { once: true }
      );
      return state.heard ?? 0;
    }, transcoded);
    expect(before).toBeGreaterThan(1);
    return async () => {
      await expect.poll(async () => (await read()).resumed).toBeDefined();
      const at = (await read()).resumed!;
      expect(Math.abs(at - before)).toBeLessThan(transcoded ? 0.01 : 0.5);
      return at;
    };
  };
  return { read, arm };
}
