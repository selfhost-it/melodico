import { execFileSync } from 'node:child_process';
import { expect, test, type Page } from '@playwright/test';
import { build } from 'vite';
import { PAGE, TOTAL } from '../tests/track-pages';
import { profiler, type Measure } from './memory';
import { trackCache } from './track-cache';
import { trackRefresh } from './track-refresh';
import { trackUpdates } from './track-updates';
import { listTraffic, loadRest, openAlbums, signOut } from './track-path';

async function tracks(page: Page, measure: Measure) {
  const { link } = await openAlbums(page);
  const { traffic } = await listTraffic(page);
  await measure('albums');
  await measure('first page', async () => {
    await link.click();
    await expect(page.getByRole('table', { name: 'Tracks' })).toHaveAttribute(
      'aria-rowcount',
      String(PAGE + 1)
    );
  });
  expect(traffic.pages).toBe(1);
  console.log(JSON.stringify(traffic));
  await measure('all pages', () => loadRest(page));
  expect(traffic.pages).toBe(TOTAL / PAGE);
  console.log(JSON.stringify(traffic));
  await signOut(page, measure);
}

declare const audioProfile: typeof import('./audio');
async function audio(page: Page, measure: Measure) {
  // Bundle the production decoder into a blank page. No web server or audio device in this path.
  const result = await build({
    configFile: false,
    logLevel: 'error',
    build: {
      write: false,
      lib: { entry: 'profile/audio.ts', name: 'audioProfile', formats: ['iife'] }
    }
  });
  const bundle = Array.isArray(result) ? result[0] : result;
  if (!bundle || !('output' in bundle)) throw new Error('Expected a browser bundle');
  await page.addScriptTag({ content: bundle.output[0].code });
  await measure('empty decoder');
  for (const action of ['first', 'second', 'keep', 'clear'] as const) {
    await measure(action, async () => {
      const traffic = await page.evaluate((step) => audioProfile.step(step), action);
      const requests = action === 'first' ? 1 : 2;
      const buffers = action === 'second' ? 2 : action === 'clear' ? 0 : 1;
      expect(traffic).toEqual({
        requests,
        bytes: requests * 57_600_044,
        planned: buffers * 115_200_000,
        pcm: buffers * 115_200_000
      });
      console.log(JSON.stringify({ action, ...traffic }));
    });
  }
  await measure('decoder idle', undefined, true);
}

const extra = new Map([
  ['cache', trackCache],
  ['updates', trackUpdates],
  ['refresh', trackRefresh]
]);
const selected = extra.get(process.env.PROFILE_TRACKS ?? '');
const scenarios = selected ? [selected] : [tracks, audio];
for (const force of [false, true]) {
  for (const scenario of scenarios) {
    test(`${scenario.name} / ${force ? 'forced' : 'natural'} GC`, async ({
      playwright,
      baseURL
    }, info) => {
      const browser = await playwright.chromium.launch();
      try {
        const revision = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
        const dirty = execFileSync('git', ['status', '--porcelain']).length > 0;
        const server =
          scenario !== audio
            ? execFileSync('../target/release/melodico', ['version'], { encoding: 'utf8' }).trim()
            : undefined;
        console.log(
          JSON.stringify({
            server,
            node: process.version,
            revision,
            dirty,
            run: info.repeatEachIndex + 1,
            scenario: scenario.name
          })
        );
        const page = await browser.newPage({ baseURL, locale: 'en-US', serviceWorkers: 'block' });
        await page.route('**/*', (route) =>
          new URL(route.request().url()).origin === baseURL ? route.continue() : route.abort()
        );
        await scenario(page, await profiler(browser, page, force));
      } finally {
        await browser.close();
      }
    });
  }
}
