import { report, type Report } from './report';
import { connectMeter } from './active';
import { PlaybackMeter, SAMPLE_MS } from './meter';

export const LIMIT_MS = 30 * 60 * 1000;

class Session {
  open = $state(false);
  running = $state(false);
  result = $state.raw<Report>();
  #timer?: ReturnType<typeof setInterval>;
  #deadline?: ReturnType<typeof setTimeout>;
  #active?: { meter: PlaybackMeter; elapsed: () => number };

  start() {
    if (this.#active || this.result) return;
    const origin = performance.now();
    const wall = Date.now();
    // Some platforms pause the high resolution clock during sleep. Keep the monotonic
    // clock for timings and use the wall clock to catch a sleeping tab on return.
    let missed = 0;
    const elapsed = () => {
      const ms = performance.now() - origin;
      const difference = Date.now() - wall - ms;
      if (difference > missed + 1250) missed = difference;
      return Math.min(LIMIT_MS, ms + missed);
    };
    this.#active = { meter: new PlaybackMeter(() => elapsed() / 1000), elapsed };
    this.running = true;
    connectMeter(this.check);
    this.#timer = setInterval(() => this.check()?.sample(), SAMPLE_MS);
    this.#deadline = setTimeout(() => this.stop(), LIMIT_MS);
  }

  check = () => {
    if (this.#active && this.#active.elapsed() >= LIMIT_MS) this.stop();
    return this.#active?.meter;
  };

  #disconnect() {
    clearInterval(this.#timer);
    clearTimeout(this.#deadline);
    connectMeter();
    this.#active = undefined;
    this.running = false;
  }

  stop() {
    if (!this.#active) return;
    const { meter, elapsed } = this.#active;
    this.#disconnect();
    meter.finish();
    this.result = report(meter, elapsed() / 1000);
  }

  discard() {
    this.#disconnect();
    this.result = undefined;
    this.open = false;
  }
}

export const diagnostics = new Session();
