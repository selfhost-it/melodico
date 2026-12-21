import { describe, expect, it } from 'vitest';
import { first, fixture, second, settle, slowHead } from './engine-fixture';

describe('seek on a transcode', () => {
  it('opens the stream again at the offset, once asked what it is', async () => {
    const { engine, audios, heads, server } = fixture();
    server.kind = 'mp3_320';
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    player.seek(61.5);
    expect(player.position).toBe(61.5);
    await settle();
    expect(audios[0].src).toBe('/api/tracks/7/stream?quality=auto&opus=ogg&offset=61.500');
    expect([audios[0].currentTime, audios[0].plays, player.state]).toEqual([0, 2, 'loading']);
    audios[0].at(2.1);
    expect(player.position).toBe(63.5);
    player.seek(10);
    await settle();
    expect(audios[0].src).toBe('/api/tracks/7/stream?quality=auto&opus=ogg&offset=10.000');
    expect(heads).toHaveLength(1);
  });

  it('stays paused when it was', async () => {
    const { engine, audios, server } = fixture();
    server.kind = 'opus_128';
    const player = engine();
    player.play(first);
    audios[0].emit('playing');
    player.pause();
    player.seek(30);
    await settle();
    expect(audios[0].src).toContain('offset=30.000');
    expect([audios[0].plays, player.state, player.position]).toEqual([1, 'paused', 30]);
  });

  it('keeps a pause that comes while the server answers', async () => {
    const { engine, audios } = fixture();
    const head = slowHead();
    const player = engine({ fetch: head.fetch });
    player.play(first);
    audios[0].emit('playing');
    player.seek(30);
    player.pause();
    head.answer();
    await settle();
    expect(audios[0].src).toContain('offset=30.000');
    expect([audios[0].plays, audios[0].paused, player.state]).toEqual([1, true, 'paused']);
  });

  it('without an answer to HEAD, takes a stream of unknown length for a transcode', async () => {
    const { engine, audios, heads, server } = fixture();
    server.kind = null;
    const player = engine();
    player.play(first);
    audios[0].duration = Infinity;
    player.seek(30);
    await settle();
    expect(audios[0].src).toContain('offset=30.000');
    audios[0].duration = 200;
    player.seek(40);
    await settle();
    expect(audios[0].currentTime).toBe(40);
    expect(heads).toHaveLength(2);
  });

  it('asks again for the next track', async () => {
    const { engine, heads, server } = fixture();
    server.kind = 'mp3_128';
    const player = engine();
    player.play(first);
    player.seek(5);
    await settle();
    player.next = second;
    player.skip();
    player.seek(5);
    await settle();
    expect(heads).toEqual([
      'HEAD /api/tracks/7/stream?quality=auto&opus=ogg',
      'HEAD /api/tracks/8/stream?quality=auto&opus=ogg'
    ]);
  });
});
