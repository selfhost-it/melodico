import { execFileSync } from 'node:child_process';
import { expect, test } from '@playwright/test';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { build } from 'vite';
import { profiler } from './memory';
import { mp3 } from './mp3';

declare const queueProfile: typeof import('./player');

test.beforeAll(async () => {
  const result = await build({
    configFile: false,
    logLevel: 'error',
    plugins: [
      svelte(),
      {
        // No interface in this bundle. Fail if playback tries to display a message.
        name: 'profile-messages',
        transform(code, id) {
          return id.endsWith('/paraglide/messages.js') ? 'export const m = {}' : code;
        }
      }
    ],
    build: {
      write: false,
      lib: { entry: 'profile/player.ts', name: 'queueProfile', formats: ['iife'] }
    }
  });
  const bundle = Array.isArray(result) ? result[0] : result;
  if (!bundle || !('output' in bundle)) throw new Error('Expected a browser bundle');
  script = bundle.output[0].code;
});

let script: string;

for (const force of [false, true]) {
  for (const seconds of force ? [8, 180, 300, 480, 600] : [300]) {
    test(`player ${seconds}s / ${force ? 'forced' : 'natural'} GC`, async ({
      playwright
    }, info) => {
      const fixture = await mp3(seconds);
      try {
        const browser = await playwright.chromium.launch();
        try {
          const page = await browser.newPage({ serviceWorkers: 'block' });
          await page.goto(fixture.url);
          await page.addScriptTag({ content: script });
          const revision = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
          const dirty = execFileSync('git', ['status', '--porcelain']).length > 0;
          console.log(
            JSON.stringify({
              revision,
              dirty,
              node: process.version,
              seconds,
              run: info.repeatEachIndex + 1
            })
          );
          const measure = await profiler(browser, page, force);
          await measure('empty player');
          const snapshot = () => page.evaluate(() => queueProfile.snapshot());
          const cycles = seconds === 300 ? 3 : 1;
          for (let cycle = 1; cycle <= cycles; cycle++) {
            await measure(`scheduled ${cycle}`, async () => {
              await page.evaluate((duration) => queueProfile.start(duration), seconds);
              await page.waitForFunction(() => queueProfile.snapshot().mode === 'buffer');
              if (seconds > 60) await page.evaluate(() => queueProfile.seek(55));
              await page.waitForFunction(() => queueProfile.snapshot().scheduled);
              const pair = await snapshot();
              console.log(JSON.stringify({ cycle, pair }));
              expect(pair.id).toBe(7);
              expect(pair.length).toBe(seconds);
              expect(pair.start).toBeCloseTo(1105 / 48_000, 6);
              expect(pair.pcm).toBeGreaterThanOrEqual(seconds * 48_000 * 2 * 4 * 2);
              expect(pair.startupMs).toBeDefined();
            });
            await measure(`ended ${cycle}`, async () => {
              await page.evaluate(() => queueProfile.seek(1.25));
              await page.waitForFunction(() => queueProfile.snapshot().id === 8);
              const promoted = await snapshot();
              expect(promoted.mode).toBe('buffer');
              expect(promoted.seam).toBe(0);
              expect(promoted.length).toBe(seconds);
              expect(promoted.start).toBeCloseTo(1105 / 48_000, 6);
              await page.evaluate(() => queueProfile.seek(0.75));
              await page.waitForFunction(() => queueProfile.snapshot().state === 'idle');
              const idle = await snapshot();
              expect(idle.id).toBe(8);
              expect(idle.position).toBe(seconds);
              expect(idle).toMatchObject({ pcm: 0, cacheIds: [] });
              const traffic = fixture.report();
              console.log(JSON.stringify({ cycle, promoted, idle, traffic }));
              expect(traffic.active).toBe(0);
              expect(traffic.requests.filter((r) => !r.media)).toHaveLength(2);
            });
          }
          await measure('queue idle', undefined, true);
          console.log(JSON.stringify({ rest: await snapshot() }));
          await measure('clear queue', async () => {
            await page.evaluate(() => queueProfile.clear());
            expect(await snapshot()).toMatchObject({ pcm: 0, cacheIds: [] });
          });
        } finally {
          await browser.close();
        }
      } finally {
        fixture.close();
      }
    });
  }
}

// Separate from memory sampling so that replay cannot affect idle or clear.
test('player replay after a decoded pair', async ({ playwright }, info) => {
  const fixture = await mp3(300);
  try {
    const browser = await playwright.chromium.launch();
    try {
      const page = await browser.newPage({ serviceWorkers: 'block' });
      await page.goto(fixture.url);
      await page.addScriptTag({ content: script });
      await page.evaluate(() => queueProfile.start(300));
      await page.waitForFunction(() => queueProfile.snapshot().mode === 'buffer');
      await page.evaluate(() => queueProfile.seek(55));
      await page.waitForFunction(() => queueProfile.snapshot().scheduled);
      await page.evaluate(() => queueProfile.seek(1.25));
      await page.waitForFunction(() => queueProfile.snapshot().id === 8);
      await page.evaluate(() => queueProfile.seek(0.75));
      await page.waitForFunction(() => queueProfile.snapshot().state === 'idle');
      const idle = await page.evaluate(() => queueProfile.snapshot());
      expect(idle.position).toBe(300);
      fixture.report();
      await page.evaluate(() => queueProfile.replay());
      await page.waitForFunction(() => {
        const { state, position } = queueProfile.snapshot();
        return state === 'playing' && position > 0.25 && position < 2;
      });
      const replay = await page.evaluate(() => queueProfile.snapshot());
      expect(replay.id).toBe(8);
      expect(replay.position).toBeLessThan(2);
      expect(replay.startupMs).toBeDefined();
      const traffic = fixture.report();
      expect(traffic.requests).toHaveLength(idle.mode === 'buffer' ? 0 : 1);
      if (traffic.requests.length)
        expect(traffic.requests[0]).toMatchObject({ track: '8', media: true });
      console.log(
        JSON.stringify({ replay, replayTraffic: traffic, run: info.repeatEachIndex + 1 })
      );
    } finally {
      await browser.close();
    }
  } finally {
    fixture.close();
  }
});

// A streaming-only successor cannot share the sample clock with the current track.
// Use a complete first track to avoid counting the long response after a client abort.
test('player bandwidth with a long successor', async ({ browser }, info) => {
  const fixture = await mp3(20, 610);
  const page = await browser.newPage({ serviceWorkers: 'block' });
  try {
    await page.goto(fixture.url);
    await page.addScriptTag({ content: script });
    const network = await page.context().newCDPSession(page);
    const requests = new Set<string>();
    let received = 0;
    await network.send('Network.enable');
    network.on('Network.requestWillBeSent', ({ requestId, request }) => {
      if (request.method === 'GET' && request.url.startsWith(fixture.url + '/api/tracks/7/stream?'))
        requests.add(requestId);
    });
    network.on('Network.dataReceived', ({ requestId, dataLength }) => {
      if (requests.has(requestId)) received += dataLength;
    });
    await page.evaluate(() => queueProfile.start(20, 610));
    // Reject a skipped or failed first track, including a skip after both bodies
    // have arrived. Position updates land on a quarter-second grid.
    await page.waitForFunction(
      () => {
        const current = queueProfile.snapshot();
        if (current.id !== 7 || current.state === 'error') throw new Error('First track cut short');
        return current.state === 'playing' && current.position >= 19.5;
      },
      undefined,
      { timeout: 30_000 }
    );
    const { startupMs, position, id } = await page.evaluate(() => queueProfile.snapshot());
    expect(id).toBe(7);
    expect(position).toBeGreaterThanOrEqual(19.5);
    await page.waitForFunction(() => {
      const current = queueProfile.snapshot();
      return current.id === 8 && current.state === 'playing' && current.position > 0;
    });
    const { requests: all, encoded } = fixture.report();
    const first = all.filter((r) => r.track === '7');
    const offered = first.reduce((sum, r) => sum + r.bytes, 0);
    console.log(
      JSON.stringify({
        run: info.repeatEachIndex + 1,
        format: 'mp3_128',
        seconds: 20,
        lastSample: position,
        encoded,
        offered,
        received,
        receivedPerMinute: received * 3,
        gets: requests.size,
        startupMs
      })
    );
    expect(startupMs).toBeDefined();
    expect(requests.size).toBe(1);
    expect(offered).toBe(encoded);
    expect(received).toBe(encoded);
    expect(all.some((r) => r.track === '8' && r.media)).toBe(true);
  } finally {
    await page.close();
    fixture.close();
  }
});
