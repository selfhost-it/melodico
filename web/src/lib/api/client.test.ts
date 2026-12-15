import { describe, expect, it, vi } from 'vitest';
import { createApi } from './client';
import { ApiError } from './errors';

function api(status: number, body: unknown) {
  const requests: Request[] = [];
  const actions = { signIn: vi.fn(), notify: vi.fn() };
  const client = createApi({
    actions,
    here: () => '/albums',
    baseUrl: 'http://melodico.test',
    fetch: async (request) => {
      requests.push(request);
      return Response.json(body, { status });
    }
  });
  return { client, requests, actions };
}

describe('createApi', () => {
  it('calls the path of the schema, with the session cookie', async () => {
    const { client, requests } = api(200, { name: 'melodico' });
    const { data } = await client.GET('/api/server/info');
    expect(data).toEqual({ name: 'melodico' });
    expect(requests[0].url).toBe('http://melodico.test/api/server/info');
    expect(requests[0].credentials).toBe('same-origin');
  });

  it('throws an ApiError, after the sign-in page on a 401', async () => {
    const { client, actions } = api(401, { error: { code: 'unauthorized', message: 'sign in' } });
    const call = client.GET('/api/server/info');
    await expect(call).rejects.toBeInstanceOf(ApiError);
    await expect(call).rejects.toMatchObject({ status: 401, code: 'unauthorized' });
    expect(actions.signIn).toHaveBeenCalledWith('/login?next=%2Falbums');
  });

  it('shows a toast on a 403', async () => {
    const { client, actions } = api(403, { error: { code: 'forbidden', message: 'admin' } });
    await expect(client.GET('/api/server/info')).rejects.toMatchObject({ code: 'forbidden' });
    expect(actions.notify).toHaveBeenCalledWith('Solo un amministratore può farlo.');
  });
});
