import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('./app', () => ({ appPlayer: () => player }));

import { api } from '../api';
import { toasts } from '../components/toast.svelte';
import { playMix } from '../home/queries';
import { m } from '../paraglide/messages';
import { FakeAudio } from './fake-audio';
import { Player } from './player.svelte';
import { playItem } from './start';

let player: Player;

beforeEach(() => {
  vi.restoreAllMocks();
  toasts.splice(0);
  player = new Player({
    create: () => new FakeAudio() as unknown as HTMLAudioElement,
    storage: { getItem: () => null, setItem: () => {} }
  });
  player.play([{ id: 1, duration_ms: 1000, title: 'T1' }]);
});

const queue = () => player.queue.tracks.map((t) => t.id);
const track = { id: 3, title: 'T3', duration_ms: 1000 };
const playlist = () => playItem({ kind: 'playlist', id: 7, target: 7 });
const mix = () => playMix({ kind: 'unplayed', track_count: 1, covers: [] } as never);

it.each([
  ['a playlist', playlist, { tracks: [{ track }] }],
  ['a mix', mix, { tracks: [track] }]
])('plays %s in place of the queue, unless the answer comes too late', async (_, press, data) => {
  vi.spyOn(api, 'POST').mockResolvedValue({} as never);
  const get = vi.spyOn(api, 'GET').mockResolvedValue({ data } as never);
  await press();
  expect(queue()).toEqual([3]);

  const late = Promise.withResolvers<never>();
  get.mockReturnValue(late.promise);
  const pressed = press();
  player.play([{ id: 2, duration_ms: 1000, title: 'T2' }]);
  late.resolve({ data } as never);
  await pressed;
  expect(queue()).toEqual([2]);
});

it.each([
  ['a playlist', playlist],
  ['a mix', mix]
])('says when the server does not give %s, and the music goes on', async (_, press) => {
  vi.spyOn(api, 'GET').mockRejectedValue(new TypeError('offline'));
  await press();
  expect([player.playing, queue()]).toEqual([true, [1]]);
  expect(toasts.map((t) => t.message)).toEqual([m.error_generic()]);
});

it('keeps the resumed track when a playlist arrives late', async () => {
  const late = Promise.withResolvers<never>();
  vi.spyOn(api, 'GET').mockReturnValue(late.promise);
  const post = vi.spyOn(api, 'POST').mockResolvedValue({} as never);
  player.pause();
  const pressed = playlist();
  player.toggle();
  expect(player.playing).toBe(true);
  late.resolve({ data: { tracks: [{ track }] } } as never);
  await pressed;
  expect(queue()).toEqual([1]);
  expect(post).not.toHaveBeenCalled();
});

it('counts the start of a playlist only if it plays', async () => {
  const post = vi.spyOn(api, 'POST').mockResolvedValue({} as never);
  const get = vi.spyOn(api, 'GET');
  get.mockResolvedValue({ data: { tracks: [{ track: { ...track, disabled: true } }] } } as never);
  await playlist();
  expect([queue(), post.mock.calls]).toEqual([[1], []]);
  get.mockResolvedValue({ data: { tracks: [{ track }] } } as never);
  await playlist();
  expect(post).toHaveBeenCalledExactlyOnceWith('/api/playlists/{id}/played', {
    params: { path: { id: 7 } }
  });
});
