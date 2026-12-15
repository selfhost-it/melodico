import { describe, expect, it } from 'vitest';
import { cutRequest } from './console';

describe('cutRequest', () => {
  const cut = cutRequest('http://127.0.0.1:4799');

  it('lets through an /api/ request of the test server that a navigation cut short', () => {
    expect(cut.test('/127.0.0.1:4799/api/events due to access control checks.')).toBe(true);
    expect(
      cut.test('/127.0.0.1:4799/api/me/home?tz=Europe%2FRome due to access control checks.')
    ).toBe(true);
    expect(
      cut.test(
        'Fetch API cannot load http://127.0.0.1:4799/api/me/prefs due to access control checks.'
      )
    ).toBe(true);
  });

  it('keeps a block of another origin, another path or another error', () => {
    for (const text of [
      'Fetch API cannot load https://example.com/api/me due to access control checks.',
      '/127.0.0.1:4800/api/events due to access control checks.',
      '/127.0.0.1:47990/api/events due to access control checks.',
      '/127.0.0.1:4799/rest/ping due to access control checks.',
      'Origin http://127.0.0.1:4799 is not allowed by Access-Control-Allow-Origin.',
      'Failed to load resource: the server responded with a status of 401 (Unauthorized)'
    ]) {
      expect(cut.test(text), text).toBe(false);
    }
  });
});
