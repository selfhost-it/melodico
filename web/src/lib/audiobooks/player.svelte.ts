import { BookPlayer } from './playback.svelte';

export { BookPlayer };

const instance = new BookPlayer();
export function appBook() {
  return instance;
}

export function connectBook(
  player: {
    playing: boolean;
    turns: number;
    pause(): void;
    engine: { volume: number; muted: boolean };
  },
  radio: { stop(): void; expanded: boolean; onstart?: () => void },
  book = appBook()
) {
  const start = radio.onstart;
  radio.onstart = () => {
    void book.stop();
    start?.();
  };
  book.onstart = () => {
    if (player.playing) player.pause();
    else player.turns++;
    radio.stop();
    radio.expanded = false;
  };
  const stop = $effect.root(() => {
    $effect(() => book.setVolume(player.engine.muted ? 0 : player.engine.volume));
  });
  const hide = () => book.flush(true);
  const hidden = () => {
    if (document.visibilityState === 'hidden') hide();
  };
  document.addEventListener('visibilitychange', hidden);
  addEventListener('pagehide', hide);
  return () => {
    stop();
    document.removeEventListener('visibilitychange', hidden);
    removeEventListener('pagehide', hide);
    radio.onstart = start;
    book.onstart = undefined;
    book.disconnect();
  };
}
