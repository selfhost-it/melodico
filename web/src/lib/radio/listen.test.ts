import { describe, expect, it, vi } from 'vitest';
import { applyEvent } from '../api/events.svelte';
import { FakeAudio } from '../player/fake-audio';
import type { Station } from './catalog';
import { Radio, appRadio, connectRadio, streamOf } from './listen.svelte';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';

// The favorites: a, b and c, in this order.
vi.mock('./mine', () => ({
  favorites: async () => ['a', 'b', 'c'].map((id) => ({ id, name: `Radio ${id}` }))
}));

const station = (id: string): Station => ({
  id,
  name: `Radio ${id}`,
  homepage: '',
  countrycode: 'IT',
  place: 'Roma',
  tags: 'jazz',
  codec: 'MP3',
  bitrate: 128,
  custom: false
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
    const audio = new FakeAudio();
    globalThis.Audio = function () {
      return audio;
    } as unknown as typeof Audio;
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
