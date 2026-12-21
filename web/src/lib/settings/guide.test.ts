import { beforeEach, expect, it } from 'vitest';
import { setLanguagePreference } from '../i18n/locale.svelte';
import { checks, environment, publicAddress, steps } from './guide';
import type { Connection } from './services';

beforeEach(() => setLanguagePreference('en'));

const origin = 'http://localhost:4747';
const url = 'https://music.example.org';
const oidc: Connection = {
  name: 'oidc',
  state: 'not_configured',
  optional_variables: [],
  variables: [
    'SERVER_PUBLIC_URL',
    'SERVER__ISSUER_URL',
    'SERVER__CLIENT_ID',
    'SERVER__CLIENT_SECRET'
  ]
};

it('uses the public address for the OIDC callback and falls back to the browser origin', () => {
  for (const [given, expected] of [
    [url + '/', url],
    [null, origin]
  ] as const) {
    const address = publicAddress(given, origin);
    const instructions = steps('oidc', address);
    expect(instructions).toHaveLength(4);
    expect(instructions[1].code).toBe(expected + '/api/auth/oidc/callback');
    expect(environment(oidc, address).split('\n')).toEqual([
      '# Sign-in with Authentik (OIDC)',
      'SERVER_PUBLIC_URL=' + expected,
      'SERVER__ISSUER_URL=https://auth.example.org/application/o/melodico/',
      'SERVER__CLIENT_ID=<client id from Authentik>',
      'SERVER__CLIENT_SECRET=<client secret from Authentik>'
    ]);
  }
});

it.each([
  ['openai', 'platform.openai.com'],
  ['google', 'aistudio.google.com'],
  ['anthropic', 'console.anthropic.com'],
  ['xai', 'console.x.ai'],
  ['moonshot', 'platform.moonshot.ai'],
  ['ollama', 'ollama pull llama3.1']
])('gives the setup steps for %s', (name, code) => {
  const instructions = steps(name, url);
  expect(instructions).toHaveLength(4);
  expect(instructions[0].code).toBe(code);
  expect(instructions[2].text).toContain('Check again');
});

it('copies names from the server with placeholders and comments out optional variables', () => {
  const ollama: Connection = {
    name: 'ollama',
    state: 'ok',
    variables: ['LOCAL__URL'],
    optional_variables: ['PROXY__USERNAME', 'PROXY__PASSWORD', 'PROXY__TOKEN']
  };
  expect(environment(ollama, origin).split('\n')).toEqual([
    '# Ollama',
    'LOCAL__URL=http://192.168.1.50:11434',
    '# Optional, if a proxy asks for them:',
    '# PROXY__USERNAME=<proxy user>',
    '# PROXY__PASSWORD=<proxy password>',
    '# PROXY__TOKEN=<proxy token>'
  ]);
  expect(environment({ ...oidc, name: 'google', variables: ['PROVIDER_KEY'] }, origin)).toBe(
    '# Google Gemini\nPROVIDER_KEY=<your API key>'
  );
  expect(checks(ollama).map((c) => c.status)).toEqual(['set', 'works']);
});

it('reports the public URL independently, even without OIDC', () => {
  expect(checks(oidc, url).map((c) => c.status)).toEqual(['set', 'missing', 'missing', 'missing']);
  expect(checks(oidc, null)[0].ok).toBe(false);
  expect(checks({ ...oidc, state: 'ok' }, null)[0].ok).toBe(false);
});

it('distinguishes hidden credentials from a failed connection without any values', () => {
  const failed: Connection = {
    name: 'openai',
    state: 'error',
    variables: ['API_KEY', 'SECRET', 'TOKEN', 'PASSWORD'],
    optional_variables: []
  };
  expect(checks(failed).map((c) => c.status)).toEqual([...Array(4).fill('set (hidden)'), 'failed']);
});
