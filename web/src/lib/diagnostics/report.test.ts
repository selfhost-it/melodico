import { afterEach, expect, it, vi } from 'vitest';
import { setup } from '../audiobooks/fake-book-player';
import { fixture, first } from '../player/engine-fixture';
import { FakeAudio } from '../player/fake-audio';
import type { Station } from '../radio/catalog';
import { Radio } from '../radio/listen.svelte';
import { json, report } from './report';
import { PlaybackMeter } from './meter';
import { diagnostics } from './session.svelte';

afterEach(() => {
  diagnostics.discard();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it('keeps content, account, endpoint, station and position sentinels out of all three summaries', async () => {
  vi.useFakeTimers();
  const marker = 'private-test-750419';
  const address = 'https://192.0.2.1/' + marker + '?token=1234567';
  const { engine, audios } = fixture();
  const player = engine();
  const { player: book, detail, media } = setup();
  const live = new FakeAudio();
  const radio = new Radio(() => live as unknown as HTMLAudioElement);
  const transmit = vi.fn();
  vi.stubGlobal('navigator', { sendBeacon: transmit });
  vi.stubGlobal('fetch', transmit);
  diagnostics.start();
  const track = { ...first, title: marker, id: 750419 };
  player.play(track);
  audios[0].emit('playing');
  audios[0].at(18.765);
  vi.advanceTimersByTime(250);
  player.stop();
  detail.book.title = marker;
  detail.book.id = 750419;
  book.play(detail, 13421);
  await Promise.resolve();
  media.emit('playing');
  media.at(13.671);
  vi.advanceTimersByTime(250);
  await book.stop();
  radio.play({ id: marker, name: marker, homepage: address } as Station);
  live.emit('playing');
  live.at(4.567);
  vi.advanceTimersByTime(250);
  diagnostics.stop();
  const result = diagnostics.result!;
  for (const medium of [result.music, result.audiobook, result.radio]) {
    expect(medium.start_seconds.count).toBe(1);
  }
  const text = json(result);
  for (const value of [
    marker,
    address,
    '192.0.2.1',
    '1234567',
    '750419',
    '18.765',
    '13.421',
    '13.671',
    '4.567'
  ]) {
    expect(text).not.toContain(value);
  }
  expect(transmit).not.toHaveBeenCalled();
  expect(json(result)).toBe(text);
});

it('keeps a fixed set of fields even across thousands of commands', () => {
  const meter = new PlaybackMeter(() => 0);
  const numericKeys = (value: ReturnType<typeof report>) => json(value).replace(/[0-9]+/g, '0');
  const before = numericKeys(report(meter, 0));
  for (let i = 0; i < 10000; i++) meter.begin('music', 'play', () => ({ position: i }));
  meter.finish();
  expect(numericKeys(report(meter, 0))).toBe(before);
});
