import { describe, expect, expectTypeOf, it, vi } from 'vitest';
import { body, createApi } from './client';
import { ApiError } from './errors';
import type { components } from './schema';

function api(status: number, body: unknown) {
  const requests: Request[] = [];
  const actions = { signIn: vi.fn(), notify: vi.fn() };
  const client = createApi({
    actions,
    here: () => '/albums',
    baseUrl: 'http://melodico.test',
    fetch: async (request) => {
      requests.push(request);
      return status === 204 ? new Response(null, { status }) : Response.json(body, { status });
    }
  });
  return { client, requests, actions };
}

describe('createApi', () => {
  it('calls the path of the schema, with the session cookie', async () => {
    const { client, requests } = api(200, { name: 'melodico' });
    const data = body(await client.GET('/api/server/info'));
    expectTypeOf(data).toEqualTypeOf<components['schemas']['ServerInfo']>();
    expect(data).toEqual({ name: 'melodico' });
    expect(requests[0].url).toBe('http://melodico.test/api/server/info');
    expect(requests[0].credentials).toBe('same-origin');
  });

  it('allows an empty logout response without reading a body', async () => {
    const { client, actions } = api(204, null);
    const answer = await client.POST('/api/auth/logout');
    expectTypeOf(answer).not.toExtend<Parameters<typeof body>[0]>();
    expect(answer.response.status).toBe(204);
    expect(answer.data).toBeUndefined();
    expect(actions.signIn).not.toHaveBeenCalled();
    expect(actions.notify).not.toHaveBeenCalled();
  });

  it('rejects a missing body when the endpoint guarantees data', async () => {
    const { client } = api(204, null);
    const answer = await client.GET('/api/server/info');
    expect(() => body(answer)).toThrow('Expected a REST response body');
  });

  it('throws an ApiError, after the sign-in page on a 401', async () => {
    const { client, actions } = api(401, { error: { code: 'unauthorized', message: 'sign in' } });
    const call = client.GET('/api/server/info').then(body);
    await expect(call).rejects.toBeInstanceOf(ApiError);
    await expect(call).rejects.toMatchObject({ status: 401, code: 'unauthorized' });
    expect(actions.signIn).toHaveBeenCalledWith('/login?next=%2Falbums');
    expect(actions.signIn).toHaveBeenCalledOnce();
    expect(actions.notify).not.toHaveBeenCalled();
  });

  it('shows a toast on a 403', async () => {
    const { client, actions } = api(403, { error: { code: 'forbidden', message: 'admin' } });
    const call = client.GET('/api/server/info').then(body);
    await expect(call).rejects.toMatchObject({ status: 403, code: 'forbidden' });
    expect(actions.notify).toHaveBeenCalledWith('Solo un amministratore può farlo.');
    expect(actions.notify).toHaveBeenCalledOnce();
    expect(actions.signIn).not.toHaveBeenCalled();
  });

  it('leaves a server error to the caller', async () => {
    const { client, actions } = api(500, { error: { code: 'internal', message: 'failed' } });
    const call = client.GET('/api/server/info').then(body);
    await expect(call).rejects.toMatchObject({ status: 500, code: 'internal', message: 'failed' });
    expect(actions.signIn).not.toHaveBeenCalled();
    expect(actions.notify).not.toHaveBeenCalled();
  });
});

it.each([401, 403])('ignores a late %i body after leaving similar authors', async (status) => {
  const reading = Promise.withResolvers<void>();
  const json = Promise.withResolvers<unknown>();
  const response = Response.json({}, { status });
  const copy = response.clone();
  vi.spyOn(response, 'clone').mockReturnValue(copy);
  vi.spyOn(copy, 'json').mockImplementation(() => {
    reading.resolve();
    return json.promise;
  });
  const actions = { signIn: vi.fn(), notify: vi.fn() };
  const client = createApi({
    actions,
    here: () => '/authors/1',
    baseUrl: 'http://melodico.test',
    fetch: async () => response
  });
  const controller = new AbortController();
  const request = client.GET('/api/audiobooks/authors/{id}/similar', {
    params: { path: { id: 1 } },
    signal: controller.signal
  });
  await reading.promise;
  controller.abort();
  if (status === 403) json.reject(controller.signal.reason);
  else json.resolve({ error: { code: 'unauthorized' } });
  await expect.soft(request).rejects.toMatchObject({ name: 'AbortError' });
  expect(actions.signIn).not.toHaveBeenCalled();
  expect(actions.notify).not.toHaveBeenCalled();
});
