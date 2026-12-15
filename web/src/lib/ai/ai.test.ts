import { describe, expect, it } from 'vitest';
import { ApiError } from '../api';
import { m } from '../paraglide/messages';
import { aiAllowed, aiErrorMessage } from './ai';

describe('aiErrorMessage', () => {
  it('names the limit reached, in the language of the interface', () => {
    const user = new ApiError(429, 'ai_user_limit', "you reached today's limit");
    expect(aiErrorMessage(user)).toBe(m.ai_user_limit());
    const server = new ApiError(429, 'ai_server_limit', "the server reached today's limit");
    expect(aiErrorMessage(server)).toBe(m.ai_server_limit());
  });

  it('leaves the other errors to the caller', () => {
    expect(aiErrorMessage(new ApiError(404, 'not_found', 'no'))).toBeNull();
    expect(aiErrorMessage(new Error('boom'))).toBeNull();
  });
});

describe('aiAllowed', () => {
  const me = { permissions: ['use_ai'] };

  it('needs a usable provider and the permission to use the AI', () => {
    expect(aiAllowed(me, { ai: true })).toBe(true);
    expect(aiAllowed(me, { ai: false })).toBe(false);
    expect(aiAllowed(me, null)).toBe(false);
    expect(aiAllowed({ permissions: [] }, { ai: true })).toBe(false);
    expect(aiAllowed(undefined, { ai: true })).toBe(false);
  });
});
