import { expect, it, vi } from 'vitest';
import { first, second, fixture } from './engine-fixture';
import { FakeAudioContext } from './fake-context';
import { OFF, type Playback } from './playback';

it('creates no context with every option off', () => {
  const context = vi.fn(new FakeAudioContext().create);
  const player = fixture().engine({ context });
  player.play(first);
  player.pause();
  player.resume();
  expect(context).not.toHaveBeenCalled();
});

it('normalizes each track, smoothly changes mode and keeps the master level separate', () => {
  const context = new FakeAudioContext();
  const { engine, audios } = fixture();
  const prefs: Playback = { ...OFF, gain: 'album' };
  const player = engine({ context: context.create, playback: () => prefs });
  const tags = { track_gain: -6.02, track_peak: 0.5, album_gain: -3.01, album_peak: 0.7 };
  player.play({ ...first, replay_gain: tags });
  const [master, a, b] = context.gains;
  expect(a.gain.value).toBeCloseTo(0.707, 3);
  player.next = { ...second, replay_gain: { ...tags, album_gain: 0 } };
  audios[0].at(195);
  audios[0].emit('ended');
  expect(b.gain.value).toBe(1);
  prefs.gain = 'track';
  audios[1].at(1);
  expect(player.gain).toBeCloseTo(0.5, 3);
  expect(b.targets).toEqual([[player.gain, 0, 0.02]]);
  player.setVolume(0.3);
  expect(master.gain.value).toBe(0.3);
  player.setMuted(true);
  expect(master.gain.value).toBe(0);
  expect(audios.map((a) => a.volume)).toEqual([1, 1]);
  player.stop();
  expect(context.state).toBe('running');
  player.dispose();
  expect(context.state).toBe('closed');
});
