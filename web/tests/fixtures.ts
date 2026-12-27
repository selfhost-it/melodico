import AxeBuilder from '@axe-core/playwright';
import {
  test as base,
  expect,
  type APIRequestContext,
  type BrowserContext,
  type Page,
  type Route
} from '@playwright/test';
import { cutRequest } from './console';
import { user } from './user';
import { serious } from './violations';

/**
 * Firefox reports a font download that a reload or a navigation cuts short (NS_BINDING_ABORTED,
 * status 2152398850) as an error; it is no fault of the page.
 */
const abortedFont = /downloadable font: download failed .*status=2152398850/;

/** The limit to check that a toast went, or never came: 6 s after it shows, any toast goes by itself. */
export const withinToastLife = { timeout: 5_000 };

/**
 * The users the running test made (newUser, accounts.ts): deleted when it ends. /users lists every user
 * of the server, so the hundreds a run would leave behind slowed it down past 5 s in WebKit.
 */
export const madeUsers: string[] = [];

/**
 * Every test of a page: it fails on an error in the console, a CSP violation among them, and on an
 * uncaught exception. `expectedErrors` lets through the errors a test causes on purpose, such as a
 * failed request.
 */
export const test = base.extend<{
  dropUsers: void;
  quietConsole: void;
  keepCoop: () => Promise<void>;
  noWebAudio: void;
  expectedErrors: RegExp[];
  webkitWebAudio: boolean;
}>({
  expectedErrors: [[], { option: true }],
  webkitWebAudio: [false, { option: true }],
  // Before the other fixtures, so it ends after them: the pages of the test are closed by then.
  dropUsers: [
    async ({ playwright, baseURL }, use) => {
      await use();
      if (madeUsers.length === 0) return;
      const admin = { request: await playwright.request.newContext({ baseURL }) };
      await signIn(admin);
      const headers = { 'sec-fetch-site': 'same-origin' };
      // By name: the test may have deleted some of its users itself.
      const made = new Set(madeUsers.splice(0));
      const list = await admin.request.get('/api/admin/users', { headers });
      expect(list.status()).toBe(200);
      const { users } = (await list.json()) as { users: { id: number; username: string }[] };
      for (const { id } of users.filter((user) => made.has(user.username))) {
        const answer = await admin.request.delete(`/api/admin/users/${id}`, { headers });
        expect(answer.status()).toBe(204);
      }
      await admin.request.post('/api/auth/logout', { headers });
      await admin.request.dispose();
    },
    { auto: true }
  ],
  /** In WebKit the pages come without COOP (`withoutCoop`); `keepCoop()` gives the next ones it back. */
  keepCoop: [
    async ({ context, browserName }, use) => {
      await use(browserName === 'webkit' ? await withoutCoop(context) : async () => {});
    },
    { auto: true }
  ],
  /** In WebKit the pages come without Web Audio (`withoutWebAudio`), unless the test sets `webkitWebAudio`. */
  noWebAudio: [
    async ({ context, browserName, webkitWebAudio }, use) => {
      if (browserName === 'webkit' && !webkitWebAudio) await context.addInitScript(withoutWebAudio);
      await use();
    },
    { auto: true }
  ],
  quietConsole: [
    async ({ page, baseURL, expectedErrors }, use) => {
      const errors: string[] = [];
      page.on('console', (message) => {
        if (message.type() === 'error') errors.push(message.text());
      });
      page.on('pageerror', (error) => errors.push(error.message));
      // Not every browser reports a CSP violation in the console: the page itself does.
      await page.addInitScript(() => {
        document.addEventListener('securitypolicyviolation', (event) => {
          console.error(`CSP violation: ${event.violatedDirective} ${event.blockedURI}`);
        });
      });
      await use();
      const expected = [abortedFont, cutRequest(baseURL!), ...expectedErrors];
      expect(errors.filter((e) => !expected.some((pattern) => pattern.test(e)))).toEqual([]);
    },
    { auto: true }
  ]
});

export { expect };

/** The heading of the Home in Italian: the greeting of the hour, then the name. */
export const homeHeading = /^(Buongiorno|Buon pomeriggio|Buonasera)\b/;

/**
 * Removes Cross-Origin-Opener-Policy from the pages `context` opens. With it, WebKit opens a page of the
 * app in a new process, and at times that navigation never commits (WebKit bug 325840): the tab stays
 * on about:blank and page.goto waits until the test times out. The Rust tests check that the
 * server sends the header. Every WebKit test runs with this (`test` above), until it calls `keepCoop`.
 * Resolves the function that removes the route again.
 * shortcut: drop it once Playwright ships a WebKit with the fix (WebKit pull request 75569).
 */
export async function withoutCoop(context: BrowserContext): Promise<() => Promise<void>> {
  const pages = (url: URL) => !/^\/(api|rest|_app)\//.test(url.pathname);
  const strip = async (route: Route) => {
    if (!route.request().isNavigationRequest()) return route.fallback();
    const response = await route.fetch();
    const headers = response.headers();
    delete headers['cross-origin-opener-policy'];
    await route.fulfill({ response, headers });
  };
  await context.route(pages, strip);
  return () => context.unroute(pages, strip);
}

/**
 * Hides Web Audio from a page: the player then plays its audio elements directly, as in a browser without
 * it. The WebKit for Linux that Playwright runs (WPE: its media go through GStreamer, Safari's through
 * AVFoundation) crashes the page at times when an element the player routes into Web Audio takes the src of
 * the next track and plays, with a pause before the change or not: 3 to 7 of 8 tries of shortcuts.spec.ts
 * with four workers. Every WebKit test runs with this (`test` above; a test that plays in a context of its own
 * adds it there), except the tests of the player (music-player.ts), which set `webkitWebAudio`: they skip
 * tracks on /dev/player and passed 88 of 88 tries.
 * shortcut: drop it once shortcuts.spec.ts passes `--repeat-each 8 --workers 4` in WebKit with
 * `webkitWebAudio` (WebKit bug 333533: a flaky assertion of GStreamer playback with MediaElementAudioSourceNode).
 */
export function withoutWebAudio(): void {
  delete (window as { AudioContext?: unknown }).AudioContext;
}

/**
 * Signs in as the admin of the test server (tests/server.sh): the session cookie goes to the browser
 * of `page`, or to an API client alone. The header stands for the browser's own, which the server checks on a POST.
 */
export async function signIn(page: { request: APIRequestContext }): Promise<void> {
  const answer = await page.request.post('/api/auth/login', {
    data: { username: user.username, password: user.password },
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(answer.status()).toBe(200);
}

/** Answers GET /api/server/info as the server does, with `change` on top. */
export async function serverInfo(page: Page, change: Record<string, unknown>): Promise<void> {
  await page.route('**/api/server/info', async (route) => {
    // The page can leave meanwhile (for the identity provider, say): nobody waits for the answer then.
    const response = await route.fetch().catch(() => undefined);
    const json = await response?.json().catch(() => undefined);
    if (json) await route.fulfill({ response, json: { ...json, ...change } }).catch(() => {});
  });
}

/**
 * Fails on the serious and critical axe violations of `page`. Call it in every test of a page. `except`
 * leaves out the rules that the test proves in another way.
 */
export async function checkA11y(page: Page, except: string[] = []): Promise<void> {
  // A fade-in lowers the contrast axe measures until it ends, and an element can fade in while axe
  // runs, such as the toast of a track the player cannot play. With reduced motion app.css
  // turns every animation off, so axe sees each element as it ends up.
  const reduced = await page.evaluate(() => matchMedia('(prefers-reduced-motion: reduce)').matches);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  try {
    const { violations } = await new AxeBuilder({ page }).disableRules(except).analyze();
    expect(serious(violations).map((v) => `${v.id}: ${v.help} (${v.nodes.length})`)).toEqual([]);
  } finally {
    // Not null: WebKit keeps 'reduce' then.
    await page.emulateMedia({ reducedMotion: reduced ? 'reduce' : 'no-preference' });
  }
}
