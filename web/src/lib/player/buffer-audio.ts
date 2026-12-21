/** A one-shot source per start, with transport controls shared with audio elements. */
export class BufferAudio extends EventTarget {
  readonly readyState = 4;
  readonly error = null;
  readonly src = '';
  ended = false;
  endsAt = 0;
  #source?: AudioBufferSourceNode;
  #updates?: ReturnType<typeof setInterval>;
  #playing?: ReturnType<typeof setTimeout>;
  #offset = 0;
  #when = 0;
  constructor(
    private readonly context: AudioContext,
    private buffer: AudioBuffer | null,
    readonly gain: GainNode,
    readonly start = 0,
    readonly length = buffer!.duration - start
  ) {
    super();
  }
  get startsAt() {
    return this.#when;
  }
  get paused() {
    return !this.#source;
  }
  get duration() {
    return this.length;
  }
  get currentTime() {
    return Math.min(
      this.length,
      this.#offset + (this.paused ? 0 : Math.max(0, this.context.currentTime - this.#when))
    );
  }
  set currentTime(at: number) {
    const offset = Math.min(this.length, Math.max(0, at));
    if (!this.paused) this.startAt(this.context.currentTime, offset);
    else {
      this.#offset = offset;
      this.ended = false;
      this.#emit('timeupdate');
    }
  }
  async play() {
    if (this.paused) this.startAt(this.context.currentTime, this.ended ? 0 : this.#offset);
  }
  startAt(when: number, offset = 0) {
    this.#stop();
    if (!this.buffer) return;
    const source = (this.#source = this.context.createBufferSource());
    source.buffer = this.buffer;
    source.connect(this.gain);
    this.#offset = offset;
    this.#when = when;
    this.ended = false;
    this.endsAt = when + (this.length - offset);
    source.onended = () => {
      if (this.#source !== source) return;
      this.#stop();
      this.#offset = this.length;
      this.ended = true;
      this.#emit('timeupdate');
      this.#emit('ended');
    };
    source.start(when, this.start + offset, this.length - offset);
    const started = () => {
      if (this.#source !== source) return;
      const wait = when - this.context.currentTime;
      if (wait > 0) {
        this.#playing = setTimeout(started, Math.max(10, wait * 1000));
        return;
      }
      this.#updates = setInterval(() => this.#emit('timeupdate'), 250);
      this.#emit('playing');
    };
    started();
  }
  pause() {
    if (this.paused) return;
    this.#offset = this.currentTime;
    this.#stop();
    this.#emit('pause');
  }
  #emit(name: string) {
    this.dispatchEvent(new Event(name));
  }
  #stop() {
    clearTimeout(this.#playing);
    clearInterval(this.#updates);
    if (!this.#source) return;
    this.#source.onended = null;
    this.#source.stop();
    this.#source.disconnect();
    this.#source = undefined;
  }
  load() {
    this.#stop();
    this.buffer = null;
    this.gain.disconnect();
  }
  removeAttribute(name: string) {
    if (name === 'src') this.load();
  }
}
