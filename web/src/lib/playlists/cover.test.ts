import { describe, expect, it, vi } from 'vitest';
import { createApi } from '../api/client';
import {
  coverFileOk,
  coverUploadMax,
  generateCover,
  playlistCoverUrl,
  previousCover,
  restoreCollage,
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
    await uploadCover(client, 7, new Blob(['png!'], { type: 'image/png' }));
    expect(requests[0].method).toBe('PUT');
    expect(requests[0].url).toBe('http://melodico.test/api/playlists/7/cover');
    expect(requests[0].headers.get('content-type')).toBe('image/png');
    expect(await requests[0].text()).toBe('png!');
  });

  it('throws the error of the server', async () => {
    const { client } = api(422);
    const upload = uploadCover(client, 7, new Blob(['x'], { type: 'image/png' }));
    await expect(upload).rejects.toMatchObject({ status: 422, code: 'invalid_image' });
  });
});

describe('restoreCollage', () => {
  it('deletes the uploaded cover', async () => {
    const { client, requests } = api();
    await restoreCollage(client, 7);
    expect(requests[0].method).toBe('DELETE');
    expect(requests[0].url).toBe('http://melodico.test/api/playlists/7/cover');
  });
});

describe('generateCover', () => {
  it('sends the prompt as the user left it, without the white space around it', async () => {
    const { client, requests } = api();
    await generateCover(client, 7, '  A fox in the snow \n');
    expect(requests[0].method).toBe('POST');
    expect(requests[0].url).toBe('http://melodico.test/api/playlists/7/cover/ai');
    expect(await requests[0].json()).toEqual({ prompt: 'A fox in the snow' });
  });
});

describe('previousCover', () => {
  it('asks for the cover before the last change', async () => {
    const { client, requests } = api();
    await previousCover(client, 7);
    expect(requests[0].method).toBe('POST');
    expect(requests[0].url).toBe('http://melodico.test/api/playlists/7/cover/previous');
  });
});
