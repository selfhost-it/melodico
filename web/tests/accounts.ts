import type { APIRequestContext, Page } from '@playwright/test';
import { expect, madeUsers, signIn, test } from './fixtures';
import { trackId } from './library';

/** The password of the users that newUser() makes: synthetic, for the tests only. */
export const password = 'e2e-coda-sintetica';

/**
 * A user of its own with `role`, so the browsers that run in parallel share no queue, rating or
 * favorite; the admin creates it (POST /api/admin/users), then `page` signs in as the new user.
 * The user goes when the test ends (`madeUsers`). Returns its name.
 */
export async function newUser(
  page: Page,
  prefix: string,
  role: 'admin' | 'user' | 'listener' = 'user'
): Promise<string> {
  await signIn(page);
  // The worker too: tests of the same prefix run side by side under --repeat-each, in the same millisecond.
  const username = `${prefix}-${Date.now()}-${test.info().workerIndex}`;
  const created = await page.request.post('/api/admin/users', {
    data: { username, password, role },
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(created.status()).toBe(201);
  madeUsers.push(username);
  await signInAs(page, username);
  return username;
}

/** Firefox without an audio device plays muted (player.spec.ts). */
export async function mute(page: Page, muted: boolean): Promise<void> {
  await page.addInitScript((muted) => {
    const Original = window.Audio;
    window.Audio = function (src?: string) {
      const audio = new Original(src);
      audio.muted = muted;
      return audio;
    } as unknown as typeof Audio;
  }, muted);
}
/** Signs `page` (or an API client alone) in as `username`, a user of `newUser`. */
export async function signInAs(
  page: { request: APIRequestContext },
  username: string
): Promise<void> {
  const answer = await page.request.post('/api/auth/login', {
    data: { username, password },
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(answer.status()).toBe(200);
}

/** The tracks the player tests queue: Lungo lasts 60 s, the other two 1 to 3 s. */
export const titles = ['Lungo', 'Blu', 'traccia_03_finale(1)'];

/**
 * Signs `page` in as a new user named `prefix` and the time; Firefox plays muted. Answers the ids of
 * `titles`.
 */
export async function listener(page: Page, prefix: string, browserName: string): Promise<number[]> {
  const username = await newUser(page, prefix);
  const ids = await Promise.all(titles.map((title) => trackId(page, title)));
  await signInAs(page, username);
  await mute(page, browserName === 'firefox');
  return ids;
}

/** Saves `ids` as the queue of the user, from the first track: the page shows it paused. */
export async function saveQueue(page: Page, ids: number[]): Promise<void> {
  const saved = await page.request.put('/api/me/queue', {
    data: { track_ids: ids, current_index: 0, position_ms: 0 },
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(saved.status()).toBe(204);
}

/** Signs `page` in as a new user with only `libraries`, set by the admin through `request`. */
export async function userWith(
  page: Page,
  request: APIRequestContext,
  prefix: string,
  libraries: { music: boolean; audiobooks: boolean; radio: boolean }
): Promise<void> {
  const headers = { 'sec-fetch-site': 'same-origin' };
  const username = await newUser(page, prefix);
  const admin = { request };
  await signIn(admin);
  const list = await admin.request.get('/api/admin/users', { headers });
  const { users } = (await list.json()) as { users: { id: number; username: string }[] };
  const id = users.find((user) => user.username === username)?.id;
  const changed = await admin.request.patch(`/api/admin/users/${id}`, {
    data: { libraries },
    headers
  });
  expect(changed.status()).toBe(204);
  await admin.request.post('/api/auth/logout', { headers });
  await admin.request.dispose();
}
