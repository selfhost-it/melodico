import { afterEach, expect, it, vi } from 'vitest';
import { fakeBook } from '../audiobooks/fake-book';
import { appBook } from '../audiobooks/player.svelte';
import { appPlayer, startPlayer, stopPlayer } from '../player/app';
import type { QueueTrack } from '../player/queue.svelte';
import { startTracks } from '../player/start';
import { FakeAudio } from '../player/fake-audio';
import type { Station } from './catalog';
import { station } from './fake-station';
import { appRadio } from './listen.svelte';
import { favorites, surprise, type Surprise } from './mine';

vi.mock('./mine', () => ({ favorites: vi.fn(), surprise: vi.fn() }));

let disconnect: (() => void) | undefined;

function endSession() {
  disconnect?.();
  disconnect = undefined;
}

afterEach(() => {
  endSession();
  vi.unstubAllGlobals();
});

function connectedRadio(stopped = false) {
  vi.stubGlobal('Audio', FakeAudio);
  vi.stubGlobal('document', new EventTarget());
  vi.stubGlobal('addEventListener', vi.fn());
  vi.stubGlobal('removeEventListener', vi.fn());
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response()));
  appBook().setAllowed(true);
  disconnect = startPlayer({ queue: false });
  const r = appRadio();
  r.play(station('x'));
  if (stopped) r.stop();
  return r;
}

function session(stopped = false) {
  const r = connectedRadio(stopped);
  const request = Promise.withResolvers<Station[]>();
  vi.mocked(favorites).mockReturnValueOnce(request.promise);
  const pending = r.step(1);
  const finishStep = async () => {
    request.resolve([station('a')]);
    await pending;
    expect(r.station?.id).toBe('x');
  };
  return { r, finishStep };
}

it('keeps the new music choice while the tracks are loading', async () => {
  const { r, finishStep } = session();
  const tracks = Promise.withResolvers<QueueTrack[]>();
  const playing = startTracks(tracks.promise);
  await finishStep();
  expect(r.on).toBe(true);
  tracks.resolve([{ id: 2, title: 'Track', duration_ms: 30000 }]);
  expect(await playing).toBe(true);
  expect(appPlayer().playing).toBe(true);
  expect(r.state).toBe('idle');
});

it('keeps the new book choice while its details are loading', async () => {
  const { r, finishStep } = session();
  const detail = Promise.withResolvers<Response>();
  vi.mocked(fetch).mockReturnValueOnce(detail.promise);
  const loading = appBook().load(3, 0);
  await finishStep();
  expect(r.on).toBe(true);
  detail.resolve(Response.json(fakeBook()));
  await loading;
  expect(appBook().playing).toBe(true);
  expect(r.state).toBe('idle');
});

it.each(['music', 'book'])('does not interrupt %s that has already started', async (source) => {
  const { r, finishStep } = session();
  if (source === 'music') appPlayer().play([{ id: 2, title: 'Track', duration_ms: 30000 }]);
  else appBook().play(fakeBook(), 0);
  await finishStep();
  expect(r.state).toBe('idle');
  expect(source === 'music' ? appPlayer().playing : appBook().playing).toBe(true);
});

it('stays idle during sign-out, before the session disconnects', async () => {
  const { r, finishStep } = session();
  const signingOut = stopPlayer();
  await finishStep();
  expect(r.state).toBe('idle');
  await signingOut;
});

it('drops a step from a stopped station when its session disconnects', async () => {
  const { r, finishStep } = session(true);
  endSession();
  await finishStep();
  expect(r.state).toBe('idle');
  expect(appRadio()).not.toBe(r);
});

for (const source of ['music', 'book']) {
  it.each([true, false])(
    `a newer station choice survives a pending ${source} request (favorites first: %s)`,
    async (favoritesFirst) => {
      const radio = connectedRadio();
      const tracks = Promise.withResolvers<QueueTrack[]>();
      const detail = Promise.withResolvers<Response>();
      vi.mocked(fetch).mockReturnValueOnce(detail.promise);
      const old = source === 'music' ? startTracks(tracks.promise) : appBook().load(3, 0);
      const stations = Promise.withResolvers<Station[]>();
      vi.mocked(favorites).mockReturnValueOnce(stations.promise);
      const step = radio.step(1);
      const finishRadio = async () => {
        stations.resolve([station('a')]);
        await step;
      };
      if (favoritesFirst) await finishRadio();
      tracks.resolve([{ id: 2, title: 'Track', duration_ms: 30000 }]);
      detail.resolve(Response.json(fakeBook()));
      await old;
      if (!favoritesFirst) {
        expect(radio.station?.id).toBe('x');
        expect(radio.on).toBe(true);
        await finishRadio();
      }
      expect(radio.station?.id).toBe('a');
      expect(radio.on).toBe(true);
      expect(appPlayer().playing).toBe(false);
      expect(appBook().playing).toBe(false);
    }
  );
}

it.each([false, true])(
  'only a new music command supersedes a surprise, new command: %s',
  async (replace) => {
    const radio = connectedRadio(true);
    const player = appPlayer();
    const track = { id: 2, title: 'Track', duration_ms: 30000 };
    player.play([track]);
    const pending = Promise.withResolvers<Surprise | null>();
    vi.mocked(surprise).mockReturnValueOnce(pending.promise);
    const next = radio.pickSurprise();
    if (replace) player.play([{ ...track, id: 3 }]);
    player.engine.state = 'playing';
    pending.resolve({ station: station('a') } as Surprise);
    await next;
    expect(radio.on).toBe(!replace);
    expect(radio.station?.id).toBe(replace ? 'x' : 'a');
    expect(player.playing).toBe(replace);
  }
);
