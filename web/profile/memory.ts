import { readFileSync } from 'node:fs';
import { setTimeout as sleep } from 'node:timers/promises';
import type { Browser, Page } from '@playwright/test';

const intervalMs = 50;
const settleMs = 350;
const restMs = 5000;

/** Sum anonymous resident pages for this one browser's renderers only. */
function anonymousBytes(pid: number) {
  const status = readFileSync(`/proc/${pid}/status`, 'utf8');
  const kb = status.match(/^RssAnon:\s+(\d+) kB$/m);
  if (!kb) throw new Error(`No RssAnon for renderer ${pid}`);
  return Number(kb[1]) * 1024;
}

export async function profiler(browser: Browser, page: Page, force: boolean) {
  const chrome = await browser.newBrowserCDPSession();
  const tab = await page.context().newCDPSession(page);
  const started = Date.now();
  const sample = async () => {
    const { usedSize, backingStorageSize } = await tab.send('Runtime.getHeapUsage');
    const { processInfo } = await chrome.send('SystemInfo.getProcessInfo');
    const renderers = processInfo.filter((p) => p.type === 'renderer');
    if (!renderers.length) throw new Error('No renderer');
    const anon = renderers.reduce((bytes, p) => bytes + anonymousBytes(p.id), 0);
    return {
      ms: Date.now() - started,
      heap: usedSize,
      backing: backingStorageSize,
      anon,
      renderers: renderers.length
    };
  };
  console.log(
    JSON.stringify({
      chromium: browser.version(),
      force,
      intervalMs,
      settleMs,
      restMs,
      unit: 'bytes'
    })
  );

  let baseline: number | undefined;
  // Sample while the operation runs. The maxima of different columns can occur at different times.
  return async (phase: string, action?: () => Promise<void>, rest = false) => {
    const samples: Awaited<ReturnType<typeof sample>>[] = [];
    let done = false;
    if (action) {
      const job = action().finally(() => (done = true));
      const monitor = async () => {
        while (!done) {
          samples.push(await sample());
          await sleep(intervalMs);
        }
      };
      await Promise.all([job, monitor()]);
    }
    samples.push(await sample());
    if (force) await tab.send('HeapProfiler.collectGarbage');
    await sleep(rest ? restMs : settleMs);
    if (force) await tab.send('HeapProfiler.collectGarbage');
    const end = await sample();
    samples.push(end);
    const peak = {
      heap: Math.max(...samples.map((s) => s.heap)),
      anon: Math.max(...samples.map((s) => s.anon)),
      backing: Math.max(...samples.map((s) => s.backing))
    };
    baseline ??= end.anon;
    const anonDelta = { peak: peak.anon - baseline, end: end.anon - baseline };
    console.log(JSON.stringify({ phase, samples: samples.length, peak, end, anonDelta }));
  };
}
export type Measure = Awaited<ReturnType<typeof profiler>>;
