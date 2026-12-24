import { defineConfig } from '@playwright/test';
import config, { resourceProfiles } from './playwright.config';

// Both audio profiles provide their own input and can run without server binaries.
export default defineConfig({
  ...config,
  testMatch: resourceProfiles,
  grep: /audio|player/,
  webServer: undefined
});
