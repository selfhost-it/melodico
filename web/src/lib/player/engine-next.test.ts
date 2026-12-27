import { describe, expect, it } from 'vitest';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { first, fixture, second, settle, slowHead } from './engine-fixture';

describe('the next track', () => {
  it('loads 15 s before the end and plays on ended, in the other element', () => {
    const { engine, audios, advanced } = fixture();
    const player = engine();
    player.play(first);
    player.next = second;
    audios[0].at(184);
    expect(audios[1].src).toBe('');
    audios[0].at(185.5);
    expect(audios[1].src).toBe('/api/tracks/8/stream?quality=auto&opus=ogg');
    expect(audios[1].paused).toBe(true);
    audios[0].ended = true;
    audios[0].emit('ended');
    expect(audios[1].paused).toBe(false);
    expect([player.track, player.duration, player.position, player.next]).toEqual([
      second,
      90,
      0,
      null
    ]);
    expect(advanced).toEqual([second]);
    expect(audios[0].src).toBe('');
    // The old element is the spare now: its events no longer move the state.
    audios[0].emit('playing');
    expect(player.state).toBe('loading');
    audios[1].emit('playing');
    expect(player.state).toBe('playing');
  });

  it('loads at once a next track that was not preloaded', () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.play(first);
    player.next = second;
    player.skip();
    expect(audios[0].src).toBe('/api/tracks/8/stream?quality=auto&opus=ogg');
    expect(player.track).toBe(second);
  });

  it('leaves the engine idle at the end without a next track', () => {
    const { engine, audios, advanced } = fixture();
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    audios[0].emit('ended');
    expect(player.state).toBe('idle');
    expect(advanced).toEqual([null]);
  });
});

describe('errors', () => {
  it('tries again once after a network error, at the same position', async () => {
    const { engine, audios, advanced } = fixture();
    const player = engine();
    player.play(first);
    player.next = second;
    audios[0].emit('playing');
    audios[0].at(30);
    audios[0].fail(2);
    await settle();
    expect(audios[0].src).toBe('/api/tracks/7/stream?quality=auto&opus=ogg#t=30.000');
    expect([player.position, player.state, player.track]).toEqual([30, 'loading', first]);
    expect(toasts).toEqual([]);
    audios[0].fail(2);
    await settle();
    expect(toasts.map((t) => t.message)).toEqual([m.player_unplayable()]);
    expect(player.track).toBe(second);
    expect(advanced).toEqual([second]);
  });

  it('tries a transcode again at the offset', async () => {
    const { engine, audios, server } = fixture();
    server.kind = 'mp3_320';
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    audios[0].at(30);
    audios[0].fail(2);
    await settle();
    expect(audios[0].src).toBe('/api/tracks/7/stream?quality=auto&opus=ogg&offset=30.000');
    expect([audios[0].currentTime, player.state]).toEqual([0, 'loading']);
  });

  it('keeps a pause that comes before the second attempt', async () => {
    const { engine, audios } = fixture();
    const head = slowHead();
    const player = engine({ fetch: head.fetch });
    player.play(first);
    audios[0].emit('playing');
    audios[0].at(30);
    audios[0].fail(2);
    player.pause();
    head.answer();
    await settle();
    expect([audios[0].plays, audios[0].paused, player.state]).toEqual([1, true, 'paused']);
    player.resume();
    head.answer();
    await settle();
    expect(audios[0].src).toContain('offset=30.000');
    expect([audios[0].plays, player.state]).toEqual([2, 'loading']);
  });

  it('a network error after the track played again has its own second attempt', async () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.play(first);
    for (const plays of [2, 3]) {
      audios[0].fail(2);
      await settle();
      expect(audios[0].plays).toBe(plays);
      audios[0].emit('playing');
    }
    expect(toasts).toEqual([]);
  });

  it('a track the browser cannot decode moves on without a second attempt', async () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.play(first);
    player.next = second;
    audios[0].fail(3);
    await settle();
    expect(toasts).toHaveLength(1);
    expect([player.track, audios[0].plays]).toEqual([second, 2]);
  });

  it('without a next track the error stays', async () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.play(first);
    audios[0].fail(3);
    await settle();
    expect(player.state).toBe('error');
  });

  it('a failed preload loads the track again when it is its turn', () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.play(first);
    player.next = second;
    audios[0].at(190);
    audios[1].fail(2);
    expect(toasts).toEqual([]);
    audios[0].emit('ended');
    expect(audios[0].src).toBe('/api/tracks/8/stream?quality=auto&opus=ogg');
    expect(audios[1].src).toBe('');
  });
});
