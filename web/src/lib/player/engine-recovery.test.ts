import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { first, fixture, second } from './engine-fixture';
import { FakeAudioContext, fakeBuffer } from './fake-context';
import { OFF } from './playback';

// A stream that breaks. The server says why: the player waits where it is unless the track is at fault.
const offline = (): Response => {
  throw new TypeError('offline');
};
const stream =
  (kind = 'original') =>
  () =>
    new Response('audio', { headers: { 'X-Melodico-Stream': kind } });
const refusal = (status: number, code?: string, headers?: HeadersInit) => () =>
  new Response(code && JSON.stringify({ error: { code, message: '' } }), { status, headers });
const busy = refusal(503, 'transcode_busy', { 'Retry-After': '5' });

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('navigator', { onLine: true });
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** `first` at 30 s, then `second`, on a server that gives `answer`. */
function playing(answer: () => Response) {
  const { engine, audios, advanced, page } = fixture();
  const start = Date.now();
  /** `asked`: the seconds at which the player asked for the stream. */
  const server = { answer, asked: [] as number[] };
  const player = engine({
    fetch: async () => {
      server.asked.push((Date.now() - start) / 1000);
      return server.answer();
    }
  });
  player.play(first);
  player.next = second;
  const [audio] = audios;
  audio.emit('playing');
  audio.at(30);
  const online = () => page.dispatchEvent(new Event('online'));
  return { player, audio, server, advanced, online };
}

it.each([
  ['a network error', 2],
  ['an error of decoding, as in Safari', 3],
  ['a stream that did not open', 4]
])('waits for the network after %s, on the same track and position', async (_, code) => {
  const { player, audio, server, advanced } = playing(offline);
  audio.fail(code);
  await vi.advanceTimersByTimeAsync(91_000);
  expect(server.asked).toEqual([0, 1, 3, 7, 15, 31, 61, 91]);
  expect([player.track, player.position, player.state]).toEqual([first, 30, 'loading']);
  expect(audio.plays).toBe(1);
  server.answer = stream();
  await vi.advanceTimersByTimeAsync(30_000);
  expect(audio.src).toMatch(/\/7\/stream\?.*#t=30\.000$/);
  expect(audio.plays).toBe(2);
  audio.emit('playing');
  expect(player.state).toBe('playing');
  expect([advanced, toasts]).toEqual([[], []]);
});

it('tries at once when the network is back, then waits from one second again', async () => {
  const { audio, server, online } = playing(offline);
  audio.fail(2);
  await vi.advanceTimersByTimeAsync(20_000);
  online();
  await vi.advanceTimersByTimeAsync(1000);
  expect(server.asked).toEqual([0, 1, 3, 7, 15, 20, 21]);
  server.answer = stream('mp3_320');
  online();
  await vi.advanceTimersByTimeAsync(0);
  expect(audio.src).toContain('offset=30.000');
});

it('gives up on a request without an answer, and asks again', async () => {
  vi.spyOn(AbortSignal, 'timeout').mockImplementation((ms) => {
    const late = new AbortController();
    setTimeout(() => late.abort(), ms);
    return late.signal;
  });
  const { engine, audios, page } = fixture();
  const requests: AbortSignal[] = [];
  const player = engine({
    fetch: (_, init) =>
      new Promise((_, reject) => {
        requests.push(init!.signal!);
        init!.signal!.addEventListener('abort', reject);
      })
  });
  player.play(first);
  audios[0].at(30);
  player.pause();
  audios[0].fail(2);
  // Play asks what the stream is before it opens one at 30 s.
  player.resume();
  await vi.advanceTimersByTimeAsync(9999);
  expect(requests).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(requests).toHaveLength(2);
  await vi.advanceTimersByTimeAsync(11_000);
  expect(requests).toHaveLength(3);
  // The network comes back during a request that left without it.
  page.dispatchEvent(new Event('online'));
  await vi.advanceTimersByTimeAsync(0);
  expect(requests.map((request) => request.aborted)).toEqual([true, true, true, false]);
  player.stop();
  expect(requests[3].aborted).toBe(true);
});

it('waits as long as a busy server asks', async () => {
  const { player, audio, server, online } = playing(busy);
  audio.fail(4);
  await vi.advanceTimersByTimeAsync(1000);
  online();
  await vi.advanceTimersByTimeAsync(13_999);
  expect(server.asked).toEqual([0, 5, 10]);
  server.answer = stream('mp3_320');
  await vi.advanceTimersByTimeAsync(1);
  expect(audio.src).toContain('offset=30.000');
  // Another listener took the free slot first.
  server.answer = busy;
  audio.fail(4);
  await vi.advanceTimersByTimeAsync(4999);
  expect(server.asked).toEqual([0, 5, 10, 15, 15]);
  expect([player.track, player.state, toasts]).toEqual([first, 'loading', []]);
});

it.each([
  ['502', refusal(502)],
  ['404 in plain text', () => new Response('404 page not found\n', { status: 404 })],
  ['404 in a JSON of its own', () => Response.json({ error: { code: 404 } }, { status: 404 })]
])('waits for a server that starts again behind a proxy, which answers %s', async (_, answer) => {
  const { player, audio, server } = playing(answer);
  audio.fail(2);
  await vi.advanceTimersByTimeAsync(3000);
  expect(server.asked).toEqual([0, 1, 3]);
  expect([player.track, toasts]).toEqual([first, []]);
});

it.each([
  ['a missing file', refusal(404, 'not_found')],
  ['a format that needs the transcoder a server lacks', refusal(503, 'transcode_unavailable')],
  ['an answer without a type', () => new Response('audio')]
])('says that the track cannot play and moves on after %s', async (_, answer) => {
  const { player, audio, server } = playing(answer);
  audio.fail(4);
  await vi.advanceTimersByTimeAsync(0);
  expect(server.asked).toEqual([0]);
  expect(toasts.map((t) => t.message)).toEqual([m.player_unplayable()]);
  expect([player.track, player.state]).toEqual([second, 'loading']);
});

it('moves on from a stream that breaks twice while the server gives it', async () => {
  const { player, audio } = playing(stream());
  audio.fail(4);
  await vi.advanceTimersByTimeAsync(0);
  expect([player.track, audio.plays, toasts]).toEqual([first, 2, []]);
  audio.fail(4);
  await vi.advanceTimersByTimeAsync(0);
  expect(player.track).toBe(second);
  expect(toasts).toHaveLength(1);
});

it.each([2, 3, 4])('error %i of a paused track changes nothing until Play', async (code) => {
  const { player, audio, server, advanced, online } = playing(offline);
  player.pause();
  audio.fail(code);
  server.answer = stream();
  online();
  await vi.advanceTimersByTimeAsync(60_000);
  expect([player.track, player.position, player.state]).toEqual([first, 30, 'paused']);
  expect([server.asked, audio.plays, advanced, toasts]).toEqual([[], 1, [], []]);
  player.resume();
  await vi.advanceTimersByTimeAsync(0);
  expect(audio.src).toContain('#t=30.000');
  expect([audio.plays, player.state]).toEqual([2, 'loading']);
});

it('a pause ends the wait, and Play tries at once', async () => {
  const { player, audio, server } = playing(offline);
  audio.fail(2);
  await vi.advanceTimersByTimeAsync(5000);
  player.pause();
  expect([player.state, vi.getTimerCount()]).toEqual(['paused', 0]);
  await vi.advanceTimersByTimeAsync(60_000);
  expect(server.asked).toEqual([0, 1, 3]);
  server.answer = stream();
  player.resume();
  await vi.advanceTimersByTimeAsync(0);
  expect(audio.src).toContain('#t=30.000');
});

it('another track ends the wait', async () => {
  const { player, audio, server } = playing(offline);
  audio.fail(2);
  await vi.advanceTimersByTimeAsync(5000);
  player.play(second);
  await vi.advanceTimersByTimeAsync(5000);
  expect(server.asked).toEqual([0, 1, 3]);
  expect(audio.src).toContain('/8/');
});

it('notices a stream that stops without an error, as in WebKit', async () => {
  const { player, audio, server } = playing(offline);
  await vi.advanceTimersByTimeAsync(9999);
  // New data, then a position that moves without an event: nothing to do.
  audio.emit('progress');
  await vi.advanceTimersByTimeAsync(9999);
  audio.currentTime = 31;
  await vi.advanceTimersByTimeAsync(10_000);
  expect(server.asked).toEqual([]);
  await vi.advanceTimersByTimeAsync(1);
  expect(server.asked).toHaveLength(1);
  expect([player.track, player.position, player.state]).toEqual([first, 30, 'loading']);
  expect(audio.src).toBe('');
  server.answer = stream();
  await vi.advanceTimersByTimeAsync(1000);
  expect(audio.src).toContain('#t=30.000');
  player.pause();
  expect(vi.getTimerCount()).toBe(0);
});

it('gives each stream twice the time of the silent one before, so a slow start plays', async () => {
  const { player, audio, server } = playing(stream());
  // Safari tells of no data before the metadata.
  audio.readyState = 0;
  const silentFor = async (seconds: number) => {
    const { length } = server.asked;
    await vi.advanceTimersByTimeAsync(seconds * 1000 - 1);
    expect(server.asked).toHaveLength(length);
    await vi.advanceTimersByTimeAsync(1);
    expect(server.asked).toHaveLength(length + 1);
  };
  const again = () => {
    player.pause();
    player.resume();
  };
  for (const start of [() => player.play(second), () => player.play(first), again]) {
    start();
    for (const seconds of [30, 60, 120]) await silentFor(seconds);
  }
  // The server gives it: it is slow, not a track to skip.
  expect([player.track, player.state, toasts]).toEqual([first, 'loading', []]);
  audio.readyState = 4;
  audio.emit('playing');
  await silentFor(10);
  // Without a network it is not slow but lost.
  vi.stubGlobal('navigator', { onLine: false });
  audio.readyState = 0;
  player.play(second);
  await silentFor(10);
});

it('gives a transcode that waited for its slot the 30 s of ffmpeg for the first data', async () => {
  const { audio, server } = playing(busy);
  audio.fail(4);
  server.answer = stream('mp3_320');
  audio.readyState = 0;
  await vi.advanceTimersByTimeAsync(34_999);
  expect(audio.src).toContain('offset=30.000');
  expect(server.asked).toEqual([0, 5]);
  await vi.advanceTimersByTimeAsync(1);
  expect(server.asked).toEqual([0, 5, 35]);
});

it('the position moves during the wait', async () => {
  const { player, audio, server, online } = playing(offline);
  // The answer about the type of the stream comes only after the error.
  player.seek(40);
  audio.fail(2);
  await vi.advanceTimersByTimeAsync(5000);
  expect([player.position, player.state]).toEqual([40, 'loading']);
  player.seek(50);
  server.answer = stream();
  online();
  await vi.advanceTimersByTimeAsync(0);
  expect(audio.src).toContain('#t=50.000');
  expect(audio.plays).toBe(2);
});

it('waits for the next track at a gapless transition', async () => {
  const { engine, audios, advanced, page } = fixture();
  const context = new FakeAudioContext();
  context.decodeAudioData = async () => fakeBuffer(8);
  const [a, b] = [first, second].map((track) => ({ ...track, duration_ms: 8000 }));
  let next: () => Response = offline;
  const player = engine({
    context: context.create,
    playback: () => ({ ...OFF, gapless: true }),
    fetch: async (url) => (String(url).includes('/8/') ? next() : stream()())
  });
  player.play(a);
  player.next = b;
  const [element, spare] = audios;
  element.emit('playing');
  element.at(0.25);
  await vi.advanceTimersByTimeAsync(10);
  element.at(0.5);
  context.currentTime = 0.4;
  await vi.advanceTimersByTimeAsync(410);
  expect(player.mode).toBe('buffer');
  // Neither the preload nor the decoder gets the next track.
  spare.fail(4);
  context.buffers[0].onended!();
  expect(element.src).toContain('/8/');
  element.fail(4);
  await vi.advanceTimersByTimeAsync(20_000);
  expect([player.track, player.state, player.position]).toEqual([b, 'loading', 0]);
  const plays = element.plays;
  next = stream();
  page.dispatchEvent(new Event('online'));
  await vi.advanceTimersByTimeAsync(0);
  expect([element.plays, element.src]).toEqual([plays + 1, expect.stringContaining('/8/')]);
  expect([advanced, toasts]).toEqual([[b], []]);
  player.stop();
});

it('offers Pause for a track that plays again before its sound comes', () => {
  const { engine, audios } = fixture();
  const player = engine();
  player.play(first);
  player.pause();
  player.resume();
  expect([player.state, audios[0].paused]).toEqual(['loading', false]);
  player.pause();
  expect([player.state, audios[0].paused]).toEqual(['paused', true]);
});

it('a finished track that plays again without the network waits at its start', async () => {
  const { player, audio, server, online } = playing(offline);
  player.next = null;
  audio.at(200);
  audio.ended = true;
  audio.emit('ended');
  expect([player.state, player.position]).toEqual(['idle', 200]);
  player.resume();
  audio.fail(2);
  await vi.advanceTimersByTimeAsync(0);
  expect([player.state, player.position]).toEqual(['loading', 0]);
  server.answer = stream();
  online();
  await vi.advanceTimersByTimeAsync(0);
  expect(audio.src).not.toContain('#t=');
});

it('a restored transcode plays from its position even if the server did not answer at first', async () => {
  const { player, audio, server } = playing(offline);
  player.cue(first, 42);
  await vi.advanceTimersByTimeAsync(0);
  server.answer = stream('mp3_320');
  player.resume();
  await vi.advanceTimersByTimeAsync(0);
  expect(audio.src).toContain('offset=42.000');
});
