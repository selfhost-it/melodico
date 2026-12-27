import { afterEach, expect, it, vi } from 'vitest';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

import { api } from '../api';
import { tracksOf } from './sources';

const track = { id: 3, title: 'T3', duration_ms: 1000, disabled: true };

afterEach(() => {
  vi.restoreAllMocks();
});

it('takes as many tracks of a smart playlist as its page shows, wherever it starts', async () => {
  const answer = { data: { tracks: [{ track }, { track: null }] } };
  const get = vi.spyOn(api, 'GET').mockResolvedValue(answer as never);
  expect(await tracksOf({ kind: 'playlist', id: 7, target: 7 })).toEqual([track]);
  expect(get).toHaveBeenCalledExactlyOnceWith('/api/playlists/{id}', {
    params: { path: { id: 7 }, query: { limit: 500 } }
  });
});
