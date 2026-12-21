import { describe, expect, it, vi } from 'vitest';
import { setLanguagePreference } from '../i18n/locale.svelte';
import { ApiError, forbiddenMessage, react, toApiError } from './errors';

function answer(status: number, body: unknown): Response {
  return new Response(typeof body === 'string' ? body : JSON.stringify(body), {
    status,
    statusText: 'Status text',
    headers: { 'content-type': typeof body === 'string' ? 'text/plain' : 'application/json' }
  });
}

function actions() {
  return { signIn: vi.fn(), notify: vi.fn() };
}

describe('toApiError', () => {
  it('preserves structured details for the caller', async () => {
    const details = { reason: 'timeout' };
    expect(
      (await toApiError(answer(502, { error: { code: 'provider_error', details } }))).details
    ).toEqual(details);
  });
  it('reads the code and the message of a JSON error', async () => {
    const error = await toApiError(
      answer(403, { error: { code: 'listener_readonly', message: 'no' } })
    );
    expect(error).toBeInstanceOf(ApiError);
    expect([error.status, error.code, error.message]).toEqual([403, 'listener_readonly', 'no']);
  });

  it('gives a code from the status to a body that is not the JSON error', async () => {
    const proxy = await toApiError(answer(502, '<html>Bad Gateway</html>'));
    expect([proxy.code, proxy.message]).toEqual(['internal', 'Status text']);
    const other = await toApiError(answer(400, { detail: 'x' }));
    expect(other.code).toBe('bad_request');
  });

  it('reads the seconds of Retry-After', async () => {
    const body = JSON.stringify({ error: { code: 'too_many_attempts', message: 'wait' } });
    const limited = await toApiError(
      new Response(body, { status: 429, headers: { 'retry-after': '42' } })
    );
    expect([limited.code, limited.retryAfter]).toEqual(['too_many_attempts', 42]);
    const plain = await toApiError(answer(401, { error: { code: 'x', message: 'y' } }));
    expect(plain.retryAfter).toBeUndefined();
  });
});

describe('react', () => {
  it('opens the sign-in page on 401 unauthorized, coming back to the page', () => {
    const a = actions();
    react(new ApiError(401, 'unauthorized', 'sign in first'), '/albums?sort=year', a);
    expect(a.signIn).toHaveBeenCalledWith('/login?next=%2Falbums%3Fsort%3Dyear');
    expect(a.notify).not.toHaveBeenCalled();
  });

  it('leaves a wrong password, and the sign-in page itself, to the caller', () => {
    const a = actions();
    react(new ApiError(401, 'invalid_credentials', 'wrong'), '/albums', a);
    react(new ApiError(401, 'unauthorized', 'sign in first'), '/login?next=%2F', a);
    expect(a.signIn).not.toHaveBeenCalled();
    expect(a.notify).not.toHaveBeenCalled();
  });

  it('shows the message of the code of a 403, in the language of the interface', () => {
    const a = actions();
    setLanguagePreference('it');
    react(new ApiError(403, 'listener_readonly', 'a listen-only user…'), '/', a);
    setLanguagePreference('en');
    react(new ApiError(403, 'forbidden', 'only an admin can do this'), '/', a);
    setLanguagePreference('it');
    expect(a.notify.mock.calls).toEqual([
      ['Con il ruolo Solo ascolto non puoi modificare nulla.'],
      ['Only an administrator can do this.']
    ]);
  });

  it('has a message for an unknown 403 code, and nothing for other errors', () => {
    expect(forbiddenMessage('new_code')).toBe('Non puoi farlo.');
    expect(forbiddenMessage('toString')).toBe('Non puoi farlo.');
    const a = actions();
    react(new ApiError(404, 'not_found', 'no such album'), '/', a);
    react(new ApiError(500, 'internal', 'Internal Server Error'), '/', a);
    expect(a.signIn).not.toHaveBeenCalled();
    expect(a.notify).not.toHaveBeenCalled();
  });
});
