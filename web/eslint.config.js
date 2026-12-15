import js from '@eslint/js';
import prettier from 'eslint-config-prettier';
import svelte from 'eslint-plugin-svelte';
import { defineConfig } from 'eslint/config';
import globals from 'globals';
import ts from 'typescript-eslint';
import noFixedText from './lint/no-fixed-text.js';

export default defineConfig(
  {
    ignores: [
      'build/',
      '.svelte-kit/',
      'test-results/',
      'playwright-report/',
      'src/lib/paraglide/',
      // Generated: pnpm gen:api
      'src/lib/api/schema.d.ts'
    ]
  },
  js.configs.recommended,
  ts.configs.recommended,
  svelte.configs.recommended,
  prettier,
  svelte.configs.prettier,
  {
    languageOptions: { globals: { ...globals.browser, ...globals.node } },
    // TypeScript checks undefined names itself:
    // https://typescript-eslint.io/troubleshooting/faqs/eslint/#i-get-errors-from-the-no-undef-rule-about-global-variables-not-being-defined-even-though-there-are-no-typescript-errors
    rules: { 'no-undef': 'off' }
  },
  {
    files: ['**/*.svelte', '**/*.svelte.ts'],
    languageOptions: {
      parserOptions: { projectService: true, extraFileExtensions: ['.svelte'], parser: ts.parser }
    }
  },
  {
    // Every text of the interface is translated; the development pages are not shipped.
    files: ['src/**/*.svelte'],
    ignores: ['src/routes/dev/**'],
    plugins: { melodico: { rules: { 'no-fixed-text': noFixedText } } },
    rules: { 'melodico/no-fixed-text': 'error' }
  }
);
