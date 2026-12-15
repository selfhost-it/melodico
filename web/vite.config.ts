import { paraglideVitePlugin } from '@inlang/paraglide-js';
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { loadEnv } from 'vite';
import { defineConfig } from 'vitest/config';

// `melodico serve` on its default port: `pnpm dev` sends the API calls there. MELODICO_API picks another
// server, as the Playwright tests do for the development pages that need one (/dev/player).
const server = loadEnv('', '.', 'MELODICO_').MELODICO_API ?? 'http://localhost:4747';

export default defineConfig({
  plugins: [
    // Messages of web/messages compiled to src/lib/paraglide (docs/i18n.md). The language comes from
    // src/lib/i18n/locale.svelte.ts, which overrides getLocale(): no strategy of Paraglide is used.
    paraglideVitePlugin({
      project: './project.inlang',
      outdir: './src/lib/paraglide',
      strategy: ['baseLocale']
    }),
    sveltekit({
      compilerOptions: {
        // Runes everywhere except in libraries.
        runes: ({ filename }) =>
          filename.split(/[/\\]/).includes('node_modules') ? undefined : true
      },
      // A static SPA: index.html answers every page, and melodico embeds the build.
      adapter: adapter({ fallback: 'index.html' }),
      // Absolute asset paths: index.html also answers deep links such as /album/42.
      paths: { relative: false },
      // The hash of the inline start script goes in a meta tag; melodico puts it in its CSP header too.
      csp: { mode: 'hash', directives: { 'script-src': ['self'] } },
      // A new build on the server shows a toast, and the next navigation loads it.
      version: { pollInterval: 5 * 60_000 },
      // src/service-worker.ts registers only in a secure context: lib/pwa/pwa.ts does it.
      serviceWorker: { register: false }
    })
  ],
  build: {
    // The last two versions of the supported browsers.
    // shortcut: fixed on 7 December 2026 (Chrome and Edge 158, Firefox 161, Safari 27); raise them
    // once a year, or when a feature needs it.
    target: ['chrome157', 'edge157', 'firefox160', 'safari26', 'ios26']
  },
  server: {
    proxy: { '/api': server, '/rest': server }
  },
  // Vitest; the Playwright tests are tests/*.spec.ts.
  test: {
    include: ['src/**/*.test.ts', 'tests/**/*.test.ts'],
    // Vitest empties CSS files unless told otherwise: the token tests read tokens.css (?raw).
    css: { include: [/tokens\.css/] }
  }
});
