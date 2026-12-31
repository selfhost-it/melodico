import { appBook, connectBook } from '../audiobooks/player.svelte';
import { userData } from '../api/events.svelte';
import type { Prefs } from '../shell/session';
import { keys, playsChanged, queryClient } from '../api/queries';
import { appRadio, connectRadio } from '../radio/listen.svelte';
import { playback } from '../search/play';
import { connectMediaSession } from './media-session.svelte';
import { NowPlayingReporter, SEND_TIMEOUT_MS } from './now-playing';
import { playbackOf } from './playback';
import { Player } from './player.svelte';
import { PlayCounter } from './plays';
import { playItem } from './start';
import { connect } from './sync';

let instance: Player | undefined;
let counter: PlayCounter | undefined;
let nowPlaying: NowPlayingReporter | undefined;
let queueSync: ReturnType<typeof connect> | undefined;

/**
 * The player of the app, one per page: made on first use, as it needs the DOM. It counts the plays
 * and tells the server what it plays.
 */
export function appPlayer(): Player {
  if (instance) return instance;
  const reporter = (nowPlaying = new NowPlayingReporter());
  return (instance = new Player({
    playback: () => playbackOf(queryClient.getQueryData<Prefs>(keys.prefs)),
    quality: () => queryClient.getQueryData<Prefs>(keys.prefs)?.stream_quality ?? 'original',
    plays: (counter = new PlayCounter({ onsent: () => playsChanged(queryClient) })),
    onchange: (engine) => {
      reporter.changed(engine);
      // A pause, the end of the queue, an error: the time listened goes to the server.
      if (['paused', 'idle', 'error'].includes(engine.state)) counter?.finish();
      // The music starts: the radio stops and gives the player back.
      if (engine.state === 'loading' || engine.state === 'playing') {
        void appBook().stop();
        // Automatic advances and buffering recovery can follow a newer radio selection.
        const radio = appRadio();
        if (radio.state !== 'idle') radio.stop();
        radio.expanded = false;
      }
    }
  }));
}

/**
 * Starts the player of the signed-in app: the queue saved on the server comes back paused, each change
 * is saved, Shift+Enter in the palette plays, the system media keys drive it. Returns the stop.
 * Without `queue`, for a user without the music library, the server keeps no queue: it would answer
 * 403, and such a user can still play books or radio.
 */
export function startPlayer({ queue }: { queue: boolean }): () => void {
  const player = appPlayer();
  const sync = queue ? connect(player) : undefined;
  const disconnect = sync ?? (() => {});
  queueSync = sync;
  const stopSession = connectMediaSession(player);
  const stopRadio = connectRadio(player);
  const stopBook = connectBook(player, appRadio());
  player.onplay = () => appRadio().cancelSelection();
  appBook().onloadstart = player.onplay;
  // Only supersede pending requests until a new station is available.
  appRadio().onselectstart = () => {
    player.turns++;
    appBook().cancelLoad();
  };
  // The page closes or hides while a track plays: what it listened to so far counts too.
  const finish = () => counter?.finish();
  const hidden = () => document.visibilityState === 'hidden' && finish();
  addEventListener('pagehide', finish);
  document.addEventListener('visibilitychange', hidden);
  playback.play = (item) => void playItem(item);
  userData.disabled = (id, disabled) => player.setDisabled(id, disabled);
  return () => {
    disconnect();
    stopSession();
    player.onplay = undefined;
    appBook().onloadstart = undefined;
    appRadio().onselectstart = undefined;
    stopBook();
    stopRadio();
    removeEventListener('pagehide', finish);
    document.removeEventListener('visibilitychange', hidden);
    playback.play = undefined;
    userData.disabled = undefined;
    // Signed out: the music stops, and whoever signs in next in this tab gets a player of their own.
    player.queueReads.abort();
    player.engine.stop();
    player.engine.dispose();
    counter?.dispose();
    instance = counter = nowPlaying = queueSync = undefined;
  };
}

/**
 * Stops playback before a sign-out, and resolves once the server has heard it: the other
 * devices see the user stop listening, and no update goes out after the session has ended, to a 401:
 * the queue not saved yet, the time listened, what plays now. A server that does not answer holds the
 * sign-out `SEND_TIMEOUT_MS` at most.
 */
export async function stopPlayer(): Promise<void> {
  // The queue first: its save reads the position, which the stop puts back to the start.
  const sync = queueSync;
  const queue = sync?.flush();
  appRadio().stop();
  instance?.engine.stop();
  const heard = Promise.all([appBook().stop(), queue, nowPlaying?.settled(), counter?.settled()]);
  await Promise.race([heard, new Promise((done) => setTimeout(done, SEND_TIMEOUT_MS))]);
  // A timed-out save and any progress behind it still belong to the old session.
  sync?.();
  appBook().setAllowed(false);
  // A play that failed again would retry after the sign-out.
  counter?.dispose();
}
