import { defineConfig, devices } from '@playwright/test';
import { devPort, devURL } from './tests/dev';
import { user } from './tests/user';

// `melodico serve` of this checkout, with the web app that `pnpm build` wrote: tests/server.sh.
const port = 4799;
// Tests that measure time: project perf below, and the tests tagged @perf in the three browsers.
const perf = '*.perf.spec.ts';

export default defineConfig({
  testDir: 'tests',
  testMatch: '*.spec.ts',
  forbidOnly: true,
  reporter: 'list',
  // Three times the defaults, 30 s and 5 s: on a machine busy with other work the longest tests need more than those.
  timeout: 90_000,
  expect: { timeout: 15_000 },
  use: { baseURL: `http://127.0.0.1:${port}` },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] }, testIgnore: perf },
    { name: 'firefox', use: { ...devices['Desktop Firefox'] }, testIgnore: perf },
    { name: 'webkit', use: { ...devices['Desktop Safari'] }, testIgnore: perf },
    // Time measurements (*.perf.spec.ts), on Chromium only. They start once the three browsers are
    // done, so no other test loads the machine while they measure; run them with one
    // worker (--workers 1), one after the other.
    {
      name: 'perf',
      use: { ...devices['Desktop Chrome'] },
      testMatch: perf,
      dependencies: ['chromium', 'firefox', 'webkit']
    }
  ],
  webServer: [
    {
      command: `tests/server.sh ${port}`,
      url: `http://127.0.0.1:${port}/healthz`,
      env: { E2E_USERNAME: user.username, E2E_PASSWORD: user.password },
      // synthlib writes the library first.
      timeout: 120_000,
      // Without it Playwright sends SIGKILL, and tests/server.sh cannot remove its temporary directory.
      gracefulShutdown: { signal: 'SIGTERM', timeout: 10_000 }
    },
    {
      // The development pages, such as /dev/components (tests/dev.ts).
      command: `pnpm dev --host 127.0.0.1 --port ${devPort} --strictPort`,
      url: `${devURL}/dev/components`,
      // /dev/player plays the tracks of the server above.
      env: { MELODICO_API: `http://127.0.0.1:${port}` },
      timeout: 120_000
    }
  ]
});
