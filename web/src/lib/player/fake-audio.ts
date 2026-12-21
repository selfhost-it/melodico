/**
 * A simulated HTMLAudioElement for the tests of the engine: it records what the engine does, and
 * `emit` sends the events a browser would.
 */
export class FakeAudio extends EventTarget {
  currentTime = 0;
  /** `HAVE_METADATA` at once; a test sets 0 for an element still before its metadata. */
  readyState = 1;
  /** NETWORK_IDLE until a test simulates an active download. */
  networkState = 1;
  /** Seconds; NaN before the metadata, Infinity for a stream of unknown length. */
  duration = NaN;
  paused = true;
  ended = false;
  volume = 1;
  preload = '';
  error: { code: number } | null = null;
  plays = 0;
  /** What play() answers: a rejection stands for a refused autoplay. */
  playResult: () => Promise<void> = () => Promise.resolve();
  #src = '';

  /** `opus`: the containers of Opus it plays, `ogg` or `webm`; `cannot`: the other types it does not play. */
  constructor(
    readonly opus: string[] = ['ogg'],
    readonly cannot: string[] = []
  ) {
    super();
  }

  get src(): string {
    return this.#src;
  }

  /** A new source starts again, as in a browser. */
  set src(value: string) {
    this.#src = value;
    this.error = null;
    this.currentTime = 0;
    this.ended = false;
  }

  canPlayType(type: string): CanPlayTypeResult {
    if (type.includes('opus'))
      return this.opus.some((c) => type.startsWith(`audio/${c};`)) ? 'probably' : '';
    return this.cannot.includes(type) ? '' : 'maybe';
  }

  play(): Promise<void> {
    this.paused = false;
    this.plays++;
    return this.playResult();
  }

  pause(): void {
    this.paused = true;
  }

  load(): void {}

  removeAttribute(name: string): void {
    if (name === 'src') this.src = '';
  }

  emit(name: string): void {
    this.dispatchEvent(new Event(name));
  }

  /** Plays up to `seconds` of its stream: a `timeupdate`. */
  at(seconds: number): void {
    this.currentTime = seconds;
    this.emit('timeupdate');
  }

  fail(code: number): void {
    this.error = { code };
    this.emit('error');
  }
}
