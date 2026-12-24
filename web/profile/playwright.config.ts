import { defineConfig } from '@playwright/test';
import { user } from '../tests/user';

// Manual Linux profiles, independent of the browser matrix and the long-task budget.
const port = 4819;
export const resourceProfiles = ['resources.spec.ts', 'player.spec.ts'];
export default defineConfig({
  testDir: '.',
  testMatch: process.env.PROFILE_BOOKS
    ? 'audiobooks.spec.ts'
    : process.env.PROFILE_TRACKS
      ? 'resources.spec.ts'
      : resourceProfiles,
  workers: 1,
  reporter: 'list',
  timeout: 180_000,
  use: { baseURL: `http://127.0.0.1:${port}` },
  webServer: {
    command: `../tests/server.sh ${port}`,
    env: {
      E2E_USERNAME: user.username,
      E2E_PASSWORD: user.password,
      E2E_RELEASE: '1',
      E2E_BOOKS: process.env.PROFILE_BOOKS ?? ''
    },
    url: `http://127.0.0.1:${port}/healthz`,
    timeout: 120_000,
    gracefulShutdown: { signal: 'SIGTERM', timeout: 10_000 }
  }
});
