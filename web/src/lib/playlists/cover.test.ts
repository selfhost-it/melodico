import { describe, expect, it, vi } from 'vitest';
import { createApi } from '../api/client';
import {
  coverFileOk,
  coverImageUrl,
  coverWhen,
  coverUploadMax,
  coverPrompt,
  generateCover,
  playlistCoverUrl,
  coverPanel,
  chooseCover,
  deleteCover,
  uploadCover
} from './cover';

function api(status = 204) {
  const requests: Request[] = [];
  const client = createApi({
    actions: { signIn: vi.fn(), notify: vi.fn() },
    here: () => '/playlists/7',
    baseUrl: 'http://melodico.test',
    fetch: async (request) => {
      requests.push(request);
      return status === 204
        ? new Response(null, { status })
        : Response.json({ error: { code: 'invalid_image', message: 'no' } }, { status });
    }
  });
  return { client, requests };
}

describe('playlistCoverUrl', () => {
  it('names the hash of the cover, so a new cover has a new URL', () => {
    expect(playlistCoverUrl({ id: 7, cover_hash: 'ab12' }, 256)).toBe(
      '/api/images/playlist/7?size=256&v=ab12'
    );
  });

  it('is undefined without a cover', () => {
    expect(playlistCoverUrl({ id: 7, cover_hash: null }, 256)).toBeUndefined();
  });
});

describe('coverFileOk', () => {
  it('takes a JPEG, PNG or WebP of at most 10 MiB', () => {
    for (const type of ['image/jpeg', 'image/png', 'image/webp']) {
      expect(coverFileOk(new Blob(['x'], { type }))).toBe(true);
    }
    expect(coverFileOk(new Blob(['x'], { type: 'image/gif' }))).toBe(false);
    expect(coverFileOk(new Blob(['x'], { type: 'text/plain' }))).toBe(false);
    const big = new Blob([new Uint8Array(coverUploadMax + 1)], { type: 'image/png' });
    expect(coverFileOk(big)).toBe(false);
  });
});

describe('uploadCover', () => {
  it('sends the image itself as the body, with its type', async () => {
    const { client, requests } = api();
    await uploadCover(client, 7, new File(['png!'], 'mix.png', { type: 'image/png' }));
    expect(requests[0].method).toBe('POST');
    expect(requests[0].url).toBe('http://melodico.test/api/playlists/7/covers/upload?name=mix.png');
    expect(requests[0].headers.get('content-type')).toBe('image/png');
    expect(await requests[0].text()).toBe('png!');
  });

  it('throws the error of the server', async () => {
    const { client } = api(422);
    const upload = uploadCover(client, 7, new File(['x'], 'x.png', { type: 'image/png' }));
    await expect(upload).rejects.toMatchObject({ status: 422, code: 'invalid_image' });
  });
});

it('reads history, selects a cover and deletes an image', async () => {
  const { client, requests } = api();
  await coverPanel(client, 7);
  await chooseCover(client, 7, { mode: 'image', image_id: 9 });
  await chooseCover(client, 7, { mode: 'collage' });
  await deleteCover(client, 7, 9);
  expect(requests.map((r) => [r.method, new URL(r.url).pathname])).toEqual([
    ['GET', '/api/playlists/7/covers'],
    ['PUT', '/api/playlists/7/cover'],
    ['PUT', '/api/playlists/7/cover'],
    ['DELETE', '/api/playlists/7/covers/9']
  ]);
  expect(await requests[1].json()).toEqual({ mode: 'image', image_id: 9 });
  expect(await requests[2].json()).toEqual({ mode: 'collage' });
});

it('sends the interface language when requesting a suggestion', async () => {
  const { client, requests } = api();
  await coverPrompt(client, 7, 'it');
  expect(requests[0].url).toBe('http://melodico.test/api/playlists/7/cover/prompt?lang=it');
});

describe('generateCover', () => {
  it('sends the prompt as the user left it, without the white space around it', async () => {
    const { client, requests } = api();
    await generateCover(client, 7, '  A fox in the snow \n');
    expect(requests[0].method).toBe('POST');
    expect(requests[0].url).toBe('http://melodico.test/api/playlists/7/covers/generate');
    expect(await requests[0].json()).toEqual({ description: 'A fox in the snow' });
  });
});

it('uses the playlist, saved image and hash for thumbnail URLs', () => {
  expect(coverImageUrl(7, { id: 5, source: 'ai', hash: 'ab', created_at: 0 }, 256)).toBe(
    '/api/images/playlist/7/covers/5?size=256&v=ab'
  );
});
it('formats history times on local calendar boundaries', () => {
  const now = new Date(2026, 11, 15, 22);
  const today = new Date(2026, 11, 15, 21, 40);
  expect(coverWhen(new Date(+now - 59000), now)).toBe('adesso');
  expect(coverWhen(now, now, 'en')).toBe('just now');
  expect(coverWhen(today, now)).toBe('oggi, 21:40');
  expect(coverWhen(today, now, 'en')).toMatch(/^today, 9:40\sPM$/);
  expect(coverWhen(new Date(2026, 11, 14, 23), now)).toBe('ieri');
  expect(coverWhen(new Date(2026, 11, 12), now)).toBe('12 dic');
  expect(coverWhen(new Date(2025, 11, 12), now, 'en')).toBe('Dec 12, 2025');
});
