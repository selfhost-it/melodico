import { appBook } from '../audiobooks/player.svelte';
import { m } from '../paraglide/messages';
import type { Station } from '../radio/catalog';
import { logoOf } from '../radio/catalog';
import { appRadio, type Radio } from '../radio/listen.svelte';
import { artistsOf, coverOf } from './now';
import type { Player } from './player.svelte';
import type { QueueTrack } from './queue.svelte';

/** What the system shows of `track` (lock screen, media keys, headset): covers of 256 and 512 px. */
export function metadataOf(track: QueueTrack): MediaMetadataInit {
  const artwork = ([256, 512] as const).flatMap((size) => {
    const src = coverOf(track, size);
    return src ? [{ src, sizes: `${size}x${size}`, type: 'image/webp' }] : [];
  });
  return { title: track.title, artist: artistsOf(track), album: track.album ?? '', artwork };
}

/** What the system shows of a station on air: the title on air, the station, its logo. */
export function stationMetadata(station: Station, title: string | null): MediaMetadataInit {
  return {
    title: title ?? station.name,
    artist: station.name,
    album: m.radio_live(),
    artwork: [{ src: logoOf(station.id) }]
  };
}

/** The seconds a seek of the system moves when it does not say (the Media Session default). */
const SEEK_OFFSET = 10;

/**
 * Connects `player` to the Media Session of the browser: the current track, the state and
 * the position go to the system, its media keys and controls come back. While `radio` shows a
 * station (`Radio.live`), they are the station's: no position, previous and next go round the
 * starting list. Returns the stop.
 */
export function connectMediaSession(
  player: Player,
  session: MediaSession | undefined = globalThis.navigator?.mediaSession,
  Metadata: typeof MediaMetadata | undefined = globalThis.MediaMetadata,
  radio: Radio = appRadio(),
  book = appBook()
): () => void {
  if (!session || !Metadata) return () => {};
  const engine = player.engine;
  const bookActions: Partial<Record<MediaSessionAction, MediaSessionActionHandler>> = {
    play: () => book.resume(),
    pause: () => book.pause(),
    previoustrack: () => book.move('previous'),
    nexttrack: () => book.move('next'),
    seekbackward: () => book.move('back'),
    seekforward: () => book.move('forward'),
    seekto: ({ seekTime }) => {
      const chapter = book.chapter;
      if (chapter && seekTime !== undefined)
        book.seek(Math.min(chapter.end_ms, chapter.start_ms + Math.max(0, seekTime) * 1000));
    }
  };
  const live = () => radio.live(!!player.queue.current);
  // The action on the station on air, else on the music.
  const either = (onRadio: (station: Station) => unknown, onMusic: () => unknown) => () => {
    const station = live();
    if (station) onRadio(station);
    else onMusic();
  };
  const seek = (to: () => number) =>
    either(
      () => {},
      () => player.seek(to())
    );
  const handlers: [MediaSessionAction, MediaSessionActionHandler][] = [
    [
      'play',
      either(
        (s) => radio.play(s),
        () => player.resume()
      )
    ],
    [
      'pause',
      either(
        () => radio.stop(),
        () => player.pause()
      )
    ],
    [
      'previoustrack',
      either(
        () => radio.step(-1),
        () => player.previous()
      )
    ],
    [
      'nexttrack',
      either(
        () => radio.step(1),
        () => player.next()
      )
    ],
    ['seekto', (d) => d.seekTime !== undefined && seek(() => d.seekTime!)()],
    ['seekbackward', (d) => seek(() => engine.position - (d.seekOffset ?? SEEK_OFFSET))()],
    ['seekforward', (d) => seek(() => engine.position + (d.seekOffset ?? SEEK_OFFSET))()]
  ];
  const handle = (handler: (action: MediaSessionAction) => MediaSessionActionHandler | null) => {
    for (const [action] of handlers) {
      try {
        session.setActionHandler(action, handler(action));
      } catch {
        // An action this browser does not know.
      }
    }
  };
  handle((action) => {
    const other = handlers.find(([a]) => a === action)![1];
    return (details) => (book.detail ? bookActions[action]?.(details) : other(details));
  });
  const state = (): MediaSessionPlaybackState =>
    book.detail
      ? book.playing
        ? 'playing'
        : 'paused'
      : live()
        ? radio.on
          ? 'playing'
          : 'paused'
        : !engine.track
          ? 'none'
          : player.playing
            ? 'playing'
            : 'paused';
  // WebKit sets the state to "playing" by itself once it admits the play of an element, a task or
  // more after play(): a station stopped before that stays "playing". The stop empties the element,
  // and `emptied` comes after that admission: the state is written again then.
  // Emptying the old stream after handover can likewise mark decoded music as paused.
  engine.onemptied = book.onemptied = radio.onemptied = () => (session.playbackState = state());
  const stop = $effect.root(() => {
    const chapter = $derived(book.chapter);
    $effect(() => {
      if (book.detail && chapter) {
        const { id, title, authors, cover_hash } = book.detail.book;
        session.metadata = new Metadata({
          title: chapter.title,
          album: title,
          artist: authors.join(', '),
          artwork: cover_hash ? [{ src: `/api/audiobooks/${id}/cover?size=512` }] : []
        });
        return;
      }
      const [track, station] = [player.queue.current, live()];
      session.metadata = station
        ? new Metadata(stationMetadata(station, radio.title))
        : track
          ? new Metadata(metadataOf(track))
          : null;
    });
    $effect(() => {
      session.playbackState = state();
    });
    $effect(() => {
      const duration = chapter ? (chapter.end_ms - chapter.start_ms) / 1000 : engine.duration;
      const position = chapter ? (book.position - chapter.start_ms) / 1000 : engine.position;
      try {
        if (
          (!chapter && (live() || !engine.track)) ||
          !(duration > 0) ||
          !Number.isFinite(duration)
        ) {
          session.setPositionState?.();
          return;
        }
        session.setPositionState?.({
          duration,
          position: Math.max(0, Math.min(position, duration)),
          playbackRate: chapter ? book.speed : 1
        });
      } catch {
        // A state the browser refuses: the system shows no position.
      }
    });
  });
  return () => {
    stop();
    engine.onemptied = book.onemptied = radio.onemptied = undefined;
    handle(() => null);
    session.metadata = null;
    session.playbackState = 'none';
  };
}
