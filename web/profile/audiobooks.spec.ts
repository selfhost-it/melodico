import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { expect, test, type Browser, type Page } from '@playwright/test';
import type { Audiobook } from '../src/lib/audiobooks/types';
import { signIn } from '../tests/fixtures';
import { profiler } from './memory';

const headers = { 'sec-fetch-site': 'same-origin' };
const size = Number(process.env.PROFILE_BOOKS);

async function prepare(page: Page) {
  await signIn(page);
  const books = async () => {
    const response = await page.request.get('/api/audiobooks?sort=added&limit=3');
    expect(response.status()).toBe(200);
    return (await response.json()) as { items: Audiobook[]; total: number };
  };
  await expect.poll(async () => (await books()).total, { timeout: 30_000 }).toBe(size);
  const { items } = await books();
  const book = items.find((b) => b.title === 'Crossing')!;
  const long = items.find((b) => b.title === 'The Open Road')!;
  const url = '/api/audiobooks/' + long.id + '/progress';
  // Begin inside the long final chapter and leave plenty of time before auto-completion.
  const response = await page.request.put(url, { headers, data: { position_ms: 10_000 } });
  expect(response.status()).toBe(200);
  await page.goto('/healthz');
  return { book, long, url };
}

function server(pid: number) {
  const stat = readFileSync(`/proc/${pid}/stat`, 'utf8').split(' ');
  const status = readFileSync(`/proc/${pid}/status`, 'utf8');
  return {
    ticks: Number(stat[13]) + Number(stat[14]),
    rss: Number(status.match(/^VmRSS:\s+(\d+) kB$/m)![1]) * 1024
  };
}

async function recorder(browser: Browser, page: Page) {
  const memory = await profiler(browser, page, false);
  const chrome = await browser.newBrowserCDPSession();
  const renderers = async () => {
    const { processInfo } = await chrome.send('SystemInfo.getProcessInfo');
    return processInfo.filter((p) => p.type === 'renderer');
  };
  const port = new URL(page.url()).port;
  const pid = Number(readFileSync(`../target/books-${port}.pid`, 'utf8'));
  return async (phase: string, action: () => Promise<void>) => {
    await page.evaluate(() => performance.clearResourceTimings());
    const before = await renderers();
    const start = server(pid);
    let usefulMs = 0;
    await memory(phase, async () => {
      const t = performance.now();
      await action();
      usefulMs = performance.now() - t;
    });
    const after = await renderers();
    const cpu = after.reduce((sum, p) => {
      const spent = p.cpuTime - (before.find((b) => b.id === p.id)?.cpuTime ?? 0);
      return sum + spent;
    }, 0);
    const end = server(pid);
    const traffic = await page.evaluate(() => {
      const entries = performance.getEntriesByType('resource') as PerformanceResourceTiming[];
      const reads = entries.filter((entry) => {
        const path = new URL(entry.name).pathname;
        return (
          path.startsWith('/api/audiobooks') &&
          !/\/(progress|favorite|cover|image|stream)$/.test(path)
        );
      });
      return {
        gets: reads.length,
        bytes: reads.reduce((n, r) => n + r.encodedBodySize, 0),
        decoded: reads.reduce((n, r) => n + r.decodedBodySize, 0),
        lists: reads.filter((r) => new URL(r.name).pathname === '/api/audiobooks').length
      };
    });
    console.log(
      JSON.stringify({
        phase,
        usefulMs,
        rendererCpuMs: cpu * 1000,
        serverTicks: end.ticks - start.ticks,
        serverRss: end.rss,
        ...traffic
      })
    );
  };
}

test('book and author visits, Home progress and events', async ({ playwright, baseURL }, info) => {
  const browser = await playwright.chromium.launch();
  try {
    expect([24, 4000]).toContain(size);
    const revision = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
    const dirty = execFileSync('git', ['status', '--porcelain']).length > 0;
    console.log(JSON.stringify({ revision, dirty, size, run: info.repeatEachIndex + 1 }));
    const page = await browser.newPage({ baseURL, locale: 'it-IT', serviceWorkers: 'block' });
    await page.route('**/*', (route) =>
      new URL(route.request().url()).origin === baseURL ? route.continue() : route.abort()
    );
    const { book, long, url } = await prepare(page);
    const measure = await recorder(browser, page);
    const visit = async (target: string) => {
      await page.goto(target, { waitUntil: 'commit' });
    };
    const ready = async (selector: string) => {
      await page.waitForFunction((s) => !!document.querySelector(s), selector);
    };
    const detail = '/audiobooks/' + book.id;
    const author = '/authors/' + book.author_ids[0];
    const shelf = '#book-others a';
    const similar = '#similar-title';
    const library = async () => {
      await measure('library', async () => {
        await visit('/audiobooks?sort=added');
        await ready(`article a[href="${detail}"]`);
      });
      const all = page.getByRole('button', { name: /^Tutti/ });
      await expect(all.locator('.count')).toHaveText(String(size));
    };
    if (process.env.PROFILE_BOOK_LIBRARY === '1') {
      await library();
      return;
    }
    await measure('direct book', async () => {
      await visit(detail);
      await ready(shelf);
    });
    await measure('book to author', async () => {
      await page.locator(shelf).click();
      await ready(similar);
    });
    await measure('back to book', async () => {
      await page.goBack();
      await ready(shelf);
    });
    await measure('direct author', async () => {
      await visit(author);
      await ready(similar);
    });
    await library();
    if (process.env.PROFILE_BOOK_AUTHOR === '1') {
      await measure('library to author', async () => {
        await page.locator(`article a[href="${author}"]`).first().click();
        await ready(similar);
      });
      return;
    }
    await measure('library to book', async () => {
      await page.locator(`article a[href="${detail}"]`).first().click();
      await ready(shelf);
    });

    const tile = page.getByRole('region', { name: 'Riprendi audiolibro', exact: true });
    const listen = tile.getByRole('button', { name: 'Riprendi ' + long.title });
    const pause = tile.getByRole('button', { name: 'Metti in pausa ' + long.title });
    await measure('home', async () => {
      await visit('/');
      await listen.waitFor();
    });
    const links = page.locator('.books > ul > li > a');
    await expect(links).toHaveCount(7);
    await expect(links.first()).toContainText(long.title);
    const saved = () =>
      page.waitForResponse(
        (response) => response.url().endsWith(url) && response.request().method() === 'PUT'
      );
    await measure('start', async () => {
      await listen.click();
      await pause.waitFor();
    });
    // The first run also covers a minute at the normal cadence, with real playback and timers.
    if (!info.repeatEachIndex) {
      await measure('minute', async () => {
        let position = 10_000;
        for (let i = 0; i < 4; i++) {
          const response = await saved();
          expect(response.status()).toBe(200);
          const { position_ms } = await response.json();
          expect(position_ms).toBeGreaterThan(position);
          position = position_ms;
        }
      });
    }
    await measure('pause', async () => {
      const pending = saved();
      await pause.click();
      expect((await pending).status()).toBe(200);
      await listen.waitFor();
    });

    // A write from another client is picked up on the next user data event.
    const other = '/api/audiobooks/' + book.id;
    expect(
      (
        await page.request.put(other + '/progress', {
          headers,
          data: { position_ms: 1000 }
        })
      ).ok()
    ).toBe(true);
    await measure('user data event', async () => {
      const toggle = book.favorite ? 'delete' : 'put';
      expect((await page.request[toggle](other + '/favorite', { headers })).ok()).toBe(true);
      await tile.getByRole('link', { name: book.title }).waitFor();
    });
    await expect(links.first()).toContainText(book.title);
    await expect(links).toHaveCount(7);
    await (
      await profiler(browser, page, false)
    )('home idle', undefined, true);
    expect((await page.request.delete(other + '/progress', { headers })).ok()).toBe(true);
  } finally {
    await browser.close();
  }
});
