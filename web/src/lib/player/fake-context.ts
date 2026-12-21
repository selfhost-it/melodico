/** Web Audio test double with a clock controlled independently of JavaScript timers. */
class FakeNode {
  connections: AudioNode[] = [];
  connect(node: AudioNode) {
    this.connections.push(node);
    return node;
  }
  disconnect() {
    this.connections = [];
  }
}

export class FakeGain extends FakeNode {
  targets: number[][] = [];
  curves: { values: Float32Array; at: number; seconds: number }[] = [];
  gain = {
    value: 1,
    cancelScheduledValues: (time: number) => {
      this.curves = this.curves.filter((c) => c.at < time);
    },
    setValueAtTime: (value: number) => {
      this.gain.value = value;
    },
    setTargetAtTime: (value: number, at: number, tau: number) => {
      this.targets.push([value, at, tau]);
      this.gain.value = value;
    },
    setValueCurveAtTime: (values: Float32Array, at: number, seconds: number) => {
      this.curves.push({ values, at, seconds });
    }
  };
}

class FakeSource extends FakeNode {
  buffer?: AudioBuffer;
  args: number[] = [];
  stopped = false;
  onended?: (() => void) | null;
  start(...args: number[]) {
    this.args = args;
  }
  stop() {
    this.stopped = true;
  }
}

export function fakeBuffer(duration = 200, sampleRate = 1000) {
  const data = new Float32Array(duration * sampleRate);
  return {
    duration,
    length: data.length,
    sampleRate,
    numberOfChannels: 1,
    getChannelData: () => data
  } as unknown as AudioBuffer;
}
export class FakeAudioContext {
  buffers: FakeSource[] = [];
  async decodeAudioData() {
    return fakeBuffer();
  }
  createBufferSource() {
    const source = new FakeSource();
    this.buffers.push(source);
    return source;
  }

  state: AudioContextState = 'running';
  currentTime = 0;
  destination = new FakeNode();
  gains: FakeGain[] = [];
  sources = new Map<HTMLMediaElement, FakeNode>();
  onstatechange?: () => void;
  create = () => this as unknown as AudioContext;
  async close() {
    this.state = 'closed';
  }
  async resume() {}
  createGain() {
    const node = new FakeGain();
    this.gains.push(node);
    return node;
  }
  createMediaElementSource(audio: HTMLMediaElement) {
    if (this.sources.has(audio)) throw new Error('Already connected');
    const source = new FakeNode();
    this.sources.set(audio, source);
    return source;
  }
}
