import { describe, expect, it } from 'vitest';
import { first, fixture, second, settle } from './engine-fixture';

describe('the stream', () => {
  it('asks for the quality auto and the Opus the browser plays', () => {
    for (const [opus, query] of [
      [['ogg', 'webm'], 'opus=ogg'],
      [['webm'], 'opus=webm&unplayable=opus'],
      [[], 'opus=none&unplayable=opus']
    ] as const) {
      const { engine, audios } = fixture();
      engine({}, [...opus]).play(first);
      expect(audios[0].src).toBe(`/api/tracks/7/stream?quality=auto&${query}`);
    }
  });
});

describe('playback', () => {
  it('goes from loading to playing, with the duration of the metadata', () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.play(first);
    expect(player.state).toBe('loading');
    expect(audios[0].plays).toBe(1);
    audios[0].emit('playing');
    expect(player.state).toBe('playing');
    expect(player.track).toBe(first);
    expect(player.duration).toBe(200);
  });

  it('pauses, buffers and resumes', () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    audios[0].emit('waiting');
    expect(player.state).toBe('buffering');
    audios[0].emit('playing');
    player.pause();
    expect([player.state, audios[0].paused]).toEqual(['paused', true]);
    player.resume();
    expect(audios[0].paused).toBe(false);
    audios[0].emit('playing');
    expect(player.state).toBe('playing');
  });

  it('starts and stops the spare element in the first gesture, for Safari', () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.play(first);
    expect([audios[1].plays, audios[1].paused, audios[1].src]).toEqual([1, true, '']);
    player.play(second);
    player.resume();
    expect(audios[1].plays).toBe(1);
  });

  it('pauses when the browser pauses by itself', () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    audios[0].emit('pause');
    expect(player.state).toBe('paused');
  });

  it('stays paused when the browser refuses to start', async () => {
    const { engine, audios } = fixture();
    const player = engine();
    audios[0].playResult = () => Promise.reject(new DOMException('', 'NotAllowedError'));
    player.play(first);
    await Promise.resolve();
    expect(player.state).toBe('paused');
  });

  it('gives the position in quarter seconds', () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.play(first);
    audios[0].at(12.34);
    expect(player.position).toBe(12.25);
  });

  it('seeks the original file in the element', async () => {
    const { engine, audios, heads } = fixture();
    const player = engine();
    player.play(first);
    player.seek(61.5);
    await settle();
    expect([audios[0].currentTime, player.position]).toEqual([61.5, 61.5]);
    expect(audios[0].src).toBe('/api/tracks/7/stream?quality=auto&opus=ogg');
    expect(heads).toEqual(['HEAD /api/tracks/7/stream?quality=auto&opus=ogg']);
    player.seek(500);
    expect(player.position).toBe(200);
  });

  it('seeks once the metadata came, for the source it was asked for', async () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.play(first);
    audios[0].readyState = 0;
    player.seek(30);
    await settle();
    expect(audios[0].currentTime).toBe(0);
    audios[0].emit('loadedmetadata');
    expect(audios[0].currentTime).toBe(30);
    player.seek(40);
    await settle();
    player.play(second);
    audios[0].emit('loadedmetadata');
    expect(audios[0].currentTime).toBe(0);
  });
});
