import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { setup } from '../audiobooks/fake-book-player';
import { connectBook } from '../audiobooks/player.svelte';
import { connectMeter } from '../diagnostics/active';
import { PlaybackMeter } from '../diagnostics/meter';
import { FakeAudio } from '../player/fake-audio';
import { Player } from '../player/player.svelte';
import type { Station } from './catalog';
import { Radio } from './listen.svelte';

const station = (id: string) => ({ id, name: 'Synthetic ' + id }) as Station;
let meter: PlaybackMeter;
let radio: Radio;
let audio: FakeAudio;
beforeEach(() => {
  vi.useFakeTimers();
  meter = new PlaybackMeter(() => Date.now() / 1000);
  connectMeter(() => meter);
  setInterval(() => meter.sample(), 250);
  audio = new FakeAudio();
  radio = new Radio(() => audio as unknown as HTMLAudioElement);
});

afterEach(() => {
  connectMeter();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function live() {
  audio.emit('playing');
  audio.at(0.25);
  vi.advanceTimersByTime(250);
}

it('waits for live progress without metadata and separates loss, EOF and explicit stops', () => {
  radio.play(station('one'));
  vi.advanceTimersByTime(3000);
  audio.emit('playing');
  vi.advanceTimersByTime(250);
  expect(meter.radio.tune_seconds.count).toBe(0);
  live();
  expect(meter.radio.tune_seconds.sum).toBe(3.5);
  vi.advanceTimersByTime(1250);
  audio.fail(2);
  expect(meter.media.radio.rebuffer_seconds).toBe(1.25);
  expect(meter.media.radio.recovery_result.failed).toBe(1);
  radio.play(station('one'));
  live();
  radio.play(station('two'));
  live();
  audio.emit('ended');
  radio.play(station('two'));
  radio.stop();
  audio.emit('ended');
  expect(audio.src).toBe('');
  expect(meter.radio).toMatchObject({
    retune_seconds: { count: 1, sum: 0.25 },
    unexpected_end: 1,
    manual_retry_result: { success: 1, cancelled: 1 },
    stop_seconds: { count: 1 }
  });
  expect(meter.media.radio).toMatchObject({
    start_attempts: 4,
    fatal_errors: 2,
    start_result: { success: 3, cancelled: 1 }
  });
});

it('counts one transition at a time from music to a book to radio and back', async () => {
  vi.stubGlobal('document', new EventTarget());
  vi.stubGlobal('addEventListener', vi.fn());
  vi.stubGlobal('removeEventListener', vi.fn());
  const { player: book, media, detail } = setup();
  const elements: FakeAudio[] = [];
  const music = new Player({
    create: () => {
      const element = new FakeAudio();
      elements.push(element);
      return element as unknown as HTMLAudioElement;
    },
    onchange(engine) {
      if (engine.state === 'loading' || engine.state === 'playing') {
        void book.stop();
        radio.stop();
      }
    }
  });
  radio.onstart = () => music.pause();
  const disconnect = connectBook(music, radio, book);
  try {
    music.play([{ id: 1, title: 'Synthetic', duration_ms: 60000 }]);
    elements[0].emit('playing');
    elements[0].at(0.25);
    vi.advanceTimersByTime(250);
    book.play(detail, 0);
    expect(elements[0].paused).toBe(true);
    media.emit('playing');
    media.at(0.25);
    vi.advanceTimersByTime(250);
    radio.play(station('one'));
    expect(media.src).toBe('');
    live();
    music.resume();
    expect(audio.src).toBe('');
    elements[0].at(0.5);
    vi.advanceTimersByTime(250);
    for (const medium of Object.values(meter.media)) {
      expect(medium.source_switch_seconds).toEqual({ count: 1, sum: 0.25 });
      expect(medium.rebuffer_events).toBe(0);
    }
    expect(meter.media.music.start_attempts).toBe(2);
  } finally {
    music.engine.stop();
    disconnect();
  }
});

it('counts one policy refusal even with a subsequent media error and permits manual retry', async () => {
  audio.playResult = async () => {
    throw new DOMException('', 'NotAllowedError');
  };
  radio.play(station('one'));
  await Promise.resolve();
  expect(radio.state).toBe('error');
  audio.fail(2);
  expect(meter.media.radio).toMatchObject({
    start_attempts: 1,
    start_result: { failed: 1, cancelled: 0 },
    fatal_errors: 1
  });
  audio.playResult = async () => {};
  radio.play(station('one'));
  live();
  expect(meter.radio.manual_retry_result.success).toBe(1);
});

it.each(['AbortError', 'NotAllowedError'])(
  'ignores a late %s on a reused radio element',
  async (name) => {
    const original = Promise.withResolvers<void>();
    audio.playResult = () => original.promise;
    radio.play(station('one'));
    audio.playResult = async () => {};
    radio.play(station('two'));
    original.reject(new DOMException('', name));
    await Promise.resolve();
    expect(radio.state).toBe('loading');
    live();
    expect(meter.media.radio).toMatchObject({
      start_attempts: 2,
      start_result: { failed: 0, success: 1, cancelled: 1 },
      fatal_errors: 0
    });
  }
);
