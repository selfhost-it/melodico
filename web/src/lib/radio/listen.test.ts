import { afterEach, describe, expect, it, vi } from 'vitest';
import { applyEvent } from '../api/events.svelte';
import { FakeAudio } from '../player/fake-audio';
import type { Station } from './catalog';
import { station } from './fake-station';
import { favorites, surprise, type Surprise } from './mine';
import { Radio, appRadio, connectRadio, streamOf } from './listen.svelte';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';

// The favorites: a, b and c, in this order.
vi.mock('./mine', () => ({
  surprise: vi.fn(),
  favorites: vi.fn(async () => ['a', 'b', 'c'].map(station))
}));

function pendingFavorites() {
  const request = Promise.withResolvers<Station[]>();
  vi.mocked(favorites).mockReturnValueOnce(request.promise);
  return request;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

function radio() {
  const audio = new FakeAudio();
  return { audio, radio: new Radio(() => audio as unknown as HTMLAudioElement) };
}

describe('the radio', () => {
  it('plays a station through the server, then stops it', () => {
    const { audio, radio: r } = radio();
    let paused = 0;
    r.onstart = () => paused++;
    r.play(station('a'));
    expect(paused).toBe(1);
    expect(audio.src).toBe(streamOf('a'));
    expect(r.state).toBe('loading');
    expect(r.playing('a')).toBe(true);
    expect([...r.heard]).toEqual([]);
    audio.emit('playing');
    expect(r.state).toBe('playing');
    expect([...r.heard]).toEqual(['a']);
    r.toggle(station('a'));
    expect(r.state).toBe('idle');
    expect(audio.paused).toBe(true);
    expect(audio.src).toBe('');
    expect(r.station?.id).toBe('a');
  });

  it('switches station, and says when one cannot play', () => {
    const { audio, radio: r } = radio();
    r.play(station('a'));
    r.toggle(station('b'));
    expect(r.playing('b')).toBe(true);
    expect(r.playing('a')).toBe(false);
    audio.fail(4);
    expect(r.state).toBe('error');
    expect(toasts.at(-1)?.message).toContain('Radio b');
  });

  it('leaves the air when the station closes its stream, and says so', () => {
    const { audio, radio: r } = radio();
    toasts.splice(0);
    r.play(station('a'));
    audio.emit('playing');
    r.play(station('b'));
    r.stop();
    audio.emit('ended');
    expect([r.state, toasts]).toEqual(['idle', []]);
    r.play(station('b'));
    audio.emit('playing');
    audio.emit('ended');
    expect([r.state, r.on, r.since]).toEqual(['error', false, null]);
    expect(toasts.map((t) => t.message)).toEqual([m.radio_unavailable({ name: 'Radio b' })]);
  });

  it('pauses the music of the app as it starts', () => {
    let paused = 0;
    const stop = connectRadio({ pause: () => paused++, engine: { volume: 1, muted: false } });
    const r = appRadio();
    vi.stubGlobal('Audio', FakeAudio);
    r.play(station('a'));
    expect(paused).toBe(1);
    expect(r.on).toBe(true);
    stop();
    expect(r.on).toBe(false);
    expect(appRadio()).not.toBe(r);
  });

  it('shows the title on air of its station only', () => {
    const { radio: r } = radio();
    r.play(station('a'));
    expect(r.title).toBeNull();
    applyEvent('radio.title', { station_id: 'a', title: 'Song' });
    expect(r.title).toBe('Song');
    applyEvent('radio.title', { station_id: 'b', title: 'Other' });
    expect(r.title).toBeNull();
    applyEvent('radio.title', { station_id: 'a', title: 'Song' });
    r.stop();
    expect(r.title).toBeNull();
    expect(r.displayTitle).toBe('Song');
    r.play(station('a'));
    expect(r.title).toBeNull();
    expect(r.displayTitle).toBeNull();
  });

  it('gives the player back to the music once stopped', () => {
    const { radio: r } = radio();
    expect(r.live(false)).toBeNull();
    r.play(station('a'));
    expect(r.live(true)?.id).toBe('a');
    r.stop();
    expect(r.live(true)).toBeNull();
    expect(r.live(false)?.id).toBe('a');
  });

  it('keeps the stopped station and freezes listening time until the next play', () => {
    vi.useFakeTimers();
    try {
      const { audio, radio: r } = radio();
      r.play(station('a'));
      expect(r.since).toBeNull();
      audio.emit('playing');
      const { since } = r;
      expect(since).toBeGreaterThan(0);
      vi.advanceTimersByTime(75_000);
      audio.emit('playing');
      expect(r.since).toBe(since);
      r.expanded = true;
      r.stop();
      expect(r.since).toBeNull();
      expect(r.stoppedDuration).toBe(75_000);
      vi.advanceTimersByTime(60_000);
      expect(r.stoppedDuration).toBe(75_000);
      expect(r.live(true)?.id).toBe('a');
      r.expanded = false;
      expect(r.live(true)).toBeNull();

      r.play(station('b'));
      expect(r.state).toBe('loading');
      expect(r.stoppedDuration).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it('stays stopped when the stream says it plays after the stop', () => {
    const { audio, radio: r } = radio();
    r.play(station('a'));
    r.stop();
    audio.emit('playing');
    expect(r.state).toBe('idle');
    expect(r.live(true)).toBeNull();
  });

  it('keeps the original order through a stop, resume and wrap in either direction', async () => {
    const { radio: r } = radio();
    const list = ['x', 'a', 'y'].map(station);
    r.toggle(list[2], list);
    list.reverse();
    await r.step(1);
    expect(r.station?.id).toBe('x');
    r.stop();
    r.toggle(station('x'));
    await r.step(-1);
    expect(r.station?.id).toBe('y');
    await r.step(-1);
    expect(r.station?.id).toBe('a');
    await r.step(1);
    expect(r.station?.id).toBe('y');
  });

  it('replaces the list on a new selection and forgets it outside that list', async () => {
    const { radio: r } = radio();
    r.play(station('x'), ['x', 'a'].map(station));
    r.play(station('x'), ['x', 'y'].map(station));
    await r.step(1);
    expect(r.station?.id).toBe('y');
    r.play(station('z'));
    await r.step(1);
    expect(r.station?.id).toBe('a');
  });

  it('keeps Stop even when favorites arrive later', async () => {
    const { audio, radio: r } = radio();
    r.onstart = vi.fn();
    r.play(station('x'));
    audio.emit('playing');
    const request = pendingFavorites();
    const pending = r.step(1);
    r.stop();
    request.resolve([station('a')]);
    await pending;
    expect([r.state, r.station?.id, audio.src, audio.plays]).toEqual(['idle', 'x', '', 1]);
    expect(r.onstart).toHaveBeenCalledOnce();
  });

  it('keeps the station selected while waiting for favorites', async () => {
    const { audio, radio: r } = radio();
    r.onstart = vi.fn();
    r.play(station('x'));
    const request = pendingFavorites();
    const pending = r.step(-1);
    r.play(station('y'));
    request.resolve([station('a')]);
    await pending;
    expect([r.station?.id, audio.src, audio.plays]).toEqual(['y', streamOf('y'), 2]);
    expect(r.onstart).toHaveBeenCalledTimes(2);
  });

  it.each(['first', 'last'])('honors only the latest step when it resolves %s', async (order) => {
    const { audio, radio: r } = radio();
    r.play(station('x'));
    const previous = pendingFavorites();
    const latest = pendingFavorites();
    const next = r.step(1);
    const back = r.step(-1);
    if (order === 'last') {
      previous.resolve([station('a')]);
      await next;
      expect(audio.src).toBe(streamOf('x'));
    }
    latest.resolve(['a', 'b'].map(station));
    await back;
    if (order === 'first') {
      previous.resolve([station('a')]);
      await next;
    }
    expect([r.station?.id, audio.src, audio.plays]).toEqual(['b', streamOf('b'), 2]);
  });

  it.each(['empty', 'error'])('leaves the stream alone on %s favorites', async (result) => {
    const { audio, radio: r } = radio();
    r.play(station('x'));
    const previous = pendingFavorites();
    const earlier = r.step(-1);
    const request = pendingFavorites();
    const pending = r.step(1);
    if (result === 'empty') request.resolve([]);
    else request.reject(new Error('offline'));
    await pending;
    previous.resolve([station('a')]);
    await earlier;
    expect([audio.src, audio.plays]).toEqual([streamOf('x'), 1]);
    await r.step(1);
    expect([audio.src, audio.plays]).toEqual([streamOf('a'), 2]);
  });

  it('goes round the favorites, and plays at the volume given', async () => {
    const { audio, radio: r } = radio();
    r.setVolume(0.4);
    r.play(station('x'));
    expect(audio.volume).toBe(0.4);
    await r.step(-1);
    expect(r.station?.id).toBe('c');
    await r.step(1);
    expect(r.station?.id).toBe('a');
    await r.step(-1);
    expect(r.station?.id).toBe('c');
    expect(audio.src).toBe(streamOf('c'));
  });
});

it.each(['stop', 'next', 'play'])('discards a late surprise after %s', async (action) => {
  const { radio: r } = radio();
  r.play(station('x'));
  const delayed = Promise.withResolvers<Surprise | null>();
  vi.mocked(surprise).mockReturnValueOnce(delayed.promise);
  const pending = r.pickSurprise();
  if (action === 'stop') r.stop();
  else if (action === 'next') await r.step(1);
  else r.play(station('y'));
  delayed.resolve({ station: station('z') } as Surprise);
  expect(await pending).toBeUndefined();
  expect(r.station?.id).toBe(action === 'stop' ? 'x' : action === 'next' ? 'a' : 'y');
  expect(r.on).toBe(action !== 'stop');
});
