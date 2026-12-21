import type { Graph } from './graph';
import { release, type Slot, type Buffered } from './slot';

/** Minimum sum of squared amplitudes across channels on a 5 ms grid. */
export function quietest(buffer: AudioBuffer, from: number, to: number, width = 0.03) {
  const { sampleRate, numberOfChannels } = buffer;
  const channels = Array.from({ length: numberOfChannels }, (_, i) => buffer.getChannelData(i));
  const size = Math.round(width * sampleRate);
  const end = Math.min(buffer.length, Math.floor(to * sampleRate));
  let best = from,
    minimum = Infinity;
  for (let step = 0; ; step++) {
    const start = Math.round((from + step * 0.005) * sampleRate);
    if (start + size > end) break;
    let energy = 0;
    for (const channel of channels) {
      for (let i = start; i < start + size; i++) energy += channel[i] * channel[i];
    }
    if (energy < minimum) {
      best = start / sampleRate;
      minimum = energy;
    }
  }
  return best;
}

/** Replace the stream in a quiet passage, without starting a second play in the queue. */
export function handover(
  graph: Graph,
  old: Slot,
  voice: Buffered,
  buffer: AudioBuffer,
  level: number,
  done: () => void,
  transcode = false
) {
  const now = graph.now(),
    position = old.offset + old.audio.currentTime + (transcode ? 0 : voice.audio.start);
  const point = quietest(buffer, position + 0.2, Math.min(position + 5, buffer.duration - 1));
  const when = now + (point - position);
  voice.audio.startAt(when, point - voice.audio.start);
  // Both voices carry the same signal, so their gains must sum to the track level.
  graph.linear(old.gain!, level, 0, when, 0.03);
  graph.linear(voice.gain, 0, level, when, 0.03);
  let timer: ReturnType<typeof setTimeout>;
  const finish = () => {
    const remaining = when + 0.1 - graph.now();
    if (remaining > 0) {
      timer = setTimeout(finish, Math.max(20, remaining * 1000));
      return;
    }
    done();
    release(old);
  };
  finish();
  return () => {
    clearTimeout(timer);
    release(voice);
    graph.set(old.gain!, level);
  };
}
