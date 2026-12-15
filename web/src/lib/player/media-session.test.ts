import { describe, expect, it } from 'vitest';
import { FakeAudio } from './fake-audio';
import { m } from '../paraglide/messages';
import type { Station } from '../radio/catalog';
import { Radio } from '../radio/listen.svelte';
import { connectMediaSession, metadataOf, stationMetadata } from './media-session.svelte';
import { Player } from './player.svelte';
import type { QueueTrack } from './queue.svelte';

const track = (id: number): QueueTrack => ({
  id,
  duration_ms: 60_000,
  title: `T${id}`,
  album: 'Blu',
  album_id: 7,
  cover_hash: 'ab12',
  artists: [{ id: 1, name: 'Ada' }]
});

/** A Media Session that records what the page gives it. */
class FakeSession {
  metadata: unknown = null;
  playbackState = 'none';
  position: MediaPositionState | undefined;
  handlers = new Map<string, MediaSessionActionHandler | null>();
  setActionHandler(action: string, handler: MediaSessionActionHandler | null) {
    if (action === 'seekto') throw new TypeError('not supported');
    this.handlers.set(action, handler);
  }
  setPositionState(state: MediaPositionState) {
    this.position = state;
  }
}
class Metadata {
  constructor(readonly init: MediaMetadataInit) {}
}

describe('metadataOf', () => {
  it('gives title, artists, album and the covers of 256 and 512', () => {
    expect(metadataOf(track(1))).toEqual({
      title: 'T1',
      artist: 'Ada',
      album: 'Blu',
      artwork: [
        { src: '/api/images/album/7?size=256&v=ab12', sizes: '256x256', type: 'image/webp' },
        { src: '/api/images/album/7?size=512&v=ab12', sizes: '512x512', type: 'image/webp' }
      ]
    });
    expect(metadataOf({ id: 2, duration_ms: 1, title: 'X' })).toEqual({
      title: 'X',
      artist: '',
      album: '',
      artwork: []
    });
  });
});

describe('connectMediaSession', () => {
  it('lets the system drive the player, and lets go on stop', () => {
    const audios: FakeAudio[] = [];
    const p = new Player({
      create: () => {
        audios.push(new FakeAudio());
        return audios.at(-1) as unknown as HTMLAudioElement;
      },
      fetch: async () => new Response(null, { headers: { 'X-Melodico-Stream': 'original' } }),
      storage: { getItem: () => null, setItem: () => {} }
    });
    const session = new FakeSession();
    const stop = connectMediaSession(
      p,
      session as unknown as MediaSession,
      Metadata as unknown as typeof MediaMetadata
    );
    // The effects that send the track, the state and the position run in a browser only (Vitest runs
    // the server build of Svelte): tests/shortcuts.spec.ts checks them.
    p.play([track(1), track(2)]);

    const action = (name: string, details = {}) =>
      session.handlers.get(name)!({ action: name, ...details } as MediaSessionActionDetails);
    expect(session.handlers.has('seekto')).toBe(false);
    action('seekforward');
    action('seekbackward', { seekOffset: 3 });
    expect(p.engine.position).toBe(7);
    action('pause');
    expect(p.playing).toBe(false);
    action('play');
    expect(audios[0].paused).toBe(false);
    action('nexttrack');
    expect(p.queue.current?.id).toBe(2);
    action('previoustrack');
    expect(p.queue.current?.id).toBe(1);

    stop();
    expect(session.metadata).toBeNull();
    expect(session.handlers.get('play')).toBeNull();
  });

  it('drives the station on air instead of the music', () => {
    const p = new Player({
      create: () => new FakeAudio() as unknown as HTMLAudioElement,
      storage: { getItem: () => null, setItem: () => {} }
    });
    const radio = new Radio(() => new FakeAudio() as unknown as HTMLAudioElement);
    const session = new FakeSession();
    const stop = connectMediaSession(
      p,
      session as unknown as MediaSession,
      Metadata as unknown as typeof MediaMetadata,
      radio
    );
    const action = (name: string) =>
      session.handlers.get(name)!({ action: name } as MediaSessionActionDetails);
    radio.play(station);
    action('pause');
    expect(radio.on).toBe(false);
    action('play');
    expect(radio.playing('a')).toBe(true);
    action('seekforward');
    expect(p.engine.position).toBe(0);
    stop();
  });

  it('is paused again after a station stopped before WebKit admitted its play', async () => {
    const session = new FakeSession();
    const task = () => new Promise((resolve) => setTimeout(resolve));
    // As WebKit: the admission of a play sets the system "playing" a task later, even after a pause;
    // load() empties the element a task later still.
    class WebKitAudio extends FakeAudio {
      play() {
        setTimeout(() => (session.playbackState = 'playing'));
        return super.play();
      }
      load() {
        setTimeout(() => this.emit('emptied'));
      }
    }
    const p = new Player({
      create: () => new FakeAudio() as unknown as HTMLAudioElement,
      storage: { getItem: () => null, setItem: () => {} }
    });
    p.restore([track(1)], 0, 0);
    const radio = new Radio(() => new WebKitAudio() as unknown as HTMLAudioElement);
    const stop = connectMediaSession(
      p,
      session as unknown as MediaSession,
      Metadata as unknown as typeof MediaMetadata,
      radio
    );
    radio.play(station);
    radio.stop();
    await task();
    await task();
    expect(session.playbackState).toBe('paused');
    stop();
  });
});

const station = { id: 'a', name: 'Radio A' } as Station;

describe('stationMetadata', () => {
  it('gives the title on air, the station and its logo', () => {
    expect(stationMetadata(station, 'Song')).toEqual({
      title: 'Song',
      artist: 'Radio A',
      album: m.radio_live(),
      artwork: [{ src: '/api/radio/stations/a/logo' }]
    });
    expect(stationMetadata(station, null).title).toBe('Radio A');
  });
});
