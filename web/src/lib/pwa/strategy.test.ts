import { describe, expect, it } from 'vitest';
import { strategy } from './strategy';

const origin = 'https://music.example';
const shell = new Set(['/_app/immutable/entry/start.abc.js', '/favicon.svg']);
const get = (path: string, mode = 'cors', method = 'GET') =>
  strategy({ method, url: origin + path, mode }, origin, shell);

describe('strategy', () => {
  it('answers the files of the build from the cache', () => {
    expect(get('/_app/immutable/entry/start.abc.js', 'no-cors')).toBe('shell');
    expect(get('/favicon.svg')).toBe('shell');
  });

  it('answers the pages of the app from the network first', () => {
    expect(get('/', 'navigate')).toBe('page');
    expect(get('/albums/42?sort=year', 'navigate')).toBe('page');
  });

  it('leaves the API, the audio and the paths of the server to the browser', () => {
    for (const path of [
      '/api/search?q=a',
      '/api/tracks/7/stream',
      '/api/images/album/1?size=64',
      '/rest/stream.view?id=1',
      '/healthz',
      '/api'
    ]) {
      expect(get(path), path).toBeUndefined();
      expect(get(path, 'navigate'), path).toBeUndefined();
    }
  });

  it('leaves other requests to the browser', () => {
    expect(get('/_app/version.json')).toBeUndefined();
    expect(get('/apiary', 'navigate')).toBe('page');
    expect(get('/favicon.svg', 'cors', 'POST')).toBeUndefined();
    expect(
      strategy(
        { method: 'GET', url: 'https://cdn.example/favicon.svg', mode: 'cors' },
        origin,
        shell
      )
    ).toBeUndefined();
  });
});
