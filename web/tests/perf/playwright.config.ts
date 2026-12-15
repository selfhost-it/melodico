import { defineConfig, devices } from '@playwright/test';

// Playwright runs this file in Node; the web app's types have no Node.
declare const process: { env: Record<string, string | undefined> };

// The measures of the web app on perf100k, against a server with that library at PERF_URL: never in CI.
export default defineConfig({
  testDir: '.',
  testMatch: '*.perf.ts',
  reporter: 'list',
  timeout: 300_000,
  use: { baseURL: process.env.PERF_URL, locale: 'it-IT' },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }]
});
