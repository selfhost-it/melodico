/** One graph for the lifetime of a music player. Routing an element into it is irreversible. */
export class Graph {
  context?: AudioContext;
  output?: GainNode;
  #voices = new WeakMap<HTMLMediaElement, GainNode>();
  #ready = false;

  constructor(
    private readonly ready: () => void,
    private readonly create = () => new AudioContext({ latencyHint: 'playback' })
  ) {}

  get running(): boolean {
    return this.context?.state === 'running';
  }

  /** Called by play and resume, while a gesture can still unlock Web Audio. */
  unlock(): void {
    if (!this.context) {
      try {
        const context = this.create();
        const output = context.createGain();
        output.connect(context.destination);
        this.output = output;
        this.context = context;
        context.onstatechange = () => {
          if (this.running) this.#connect();
          else if (context.state !== 'closed') void context.resume().catch(() => {});
        };
      } catch {
        return;
      }
    }
    void this.context.resume().catch(() => {});
    if (this.running) this.#connect();
  }

  #connect(): void {
    if (this.#ready) return;
    this.#ready = true;
    this.ready();
  }

  gain() {
    const node = this.context!.createGain();
    node.connect(this.output!);
    return node;
  }

  voice(audio: HTMLMediaElement): GainNode | undefined {
    const known = this.#voices.get(audio);
    if (known || !this.running) return known;
    const context = this.context!;
    const node = this.gain();
    context.createMediaElementSource(audio).connect(node);
    this.#voices.set(audio, node);
    return node;
  }

  now(): number {
    return this.context?.currentTime ?? 0;
  }

  set(node: GainNode, value: number, seconds = 0): void {
    const now = this.now();
    node.gain.cancelScheduledValues(0);
    if (seconds > 0) node.gain.setTargetAtTime(value, now, seconds / 5);
    else node.gain.setValueAtTime(value, now);
  }

  fade(node: GainNode, from: number, to: number, at: number, seconds: number) {
    const curve = Float32Array.from({ length: 64 }, (_, i) => {
      const angle = (Math.PI * i) / 126;
      return from * Math.cos(angle) + to * Math.sin(angle);
    });
    curve[63] = to;
    this.#ramp(node, curve, at, seconds);
  }

  linear(node: GainNode, from: number, to: number, at: number, seconds: number) {
    this.#ramp(node, Float32Array.of(from, to), at, seconds);
  }

  #ramp(node: GainNode, curve: Float32Array<ArrayBuffer>, at: number, seconds: number) {
    node.gain.cancelScheduledValues(0);
    node.gain.setValueAtTime(curve[0], this.now());
    node.gain.setValueCurveAtTime(curve, at, seconds);
  }

  close(): void {
    if (!this.context) return;
    this.context.onstatechange = null;
    void this.context.close().catch(() => {});
    this.context = undefined;
    this.output = undefined;
  }
}
