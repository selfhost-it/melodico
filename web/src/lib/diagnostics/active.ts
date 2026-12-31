import type { PlaybackMeter } from './meter';

// No listeners, timers or measurements by default. The session checks its deadline on
// every command, including the first one after the browser wakes up.
let current: (() => PlaybackMeter | undefined) | undefined;

export function connectMeter(read?: typeof current) {
  current = read;
}

export function diagnosing() {
  return current?.();
}
