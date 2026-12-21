type AudioSession = { type: string };

/** Ten seconds of mono PCM silence. A local loop needs no server stream or audio asset. */
function silence() {
  const rate = 8000;
  const bytes = rate * 10 * 2;
  const wav = new Uint8Array(44 + bytes);
  const view = new DataView(wav.buffer);
  const text = new TextEncoder();
  wav.set(text.encode('RIFF'));
  view.setUint32(4, 36 + bytes, true);
  wav.set(text.encode('WAVEfmt '), 8);
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  wav.set(text.encode('data'), 36);
  view.setUint32(40, bytes, true);
  return new Blob([wav], { type: 'audio/wav' });
}

/** Keep an unmuted media element playing across the switch to Web Audio buffers.
 * Media Session metadata and positions always come from the real queue and track. */
export class AudioFocus {
  #audio?: HTMLAudioElement;
  #url?: string;
  #request?: object;
  #restore?: () => void;
  #resume?: () => void;

  constructor(
    private readonly lost: () => (() => void) | undefined,
    private readonly create = () => new Audio()
  ) {}

  get active() {
    return !!this.#request && !!this.#audio && !this.#audio.paused && !this.#audio.error;
  }

  /** Select the playback category before opening the audio context, including on iOS. */
  playback() {
    this.#resume = undefined;
    if (this.#restore) return;
    try {
      const session = (globalThis.navigator as Navigator & { audioSession?: AudioSession })
        ?.audioSession;
      if (!session || session.type === 'playback') return;
      const previous = session.type;
      session.type = 'playback';
      this.#restore = () => {
        if (session.type === 'playback') session.type = previous;
      };
    } catch {
      // An unavailable or restricted audio session leaves the browser's category in effect.
    }
  }

  /** Start in the same gesture as the streaming element. Never mute this element. */
  start() {
    if (this.active) return;
    try {
      if (!this.#audio) {
        const audio = this.create();
        audio.loop = true;
        this.#url = URL.createObjectURL(silence());
        audio.src = this.#url;
        audio.addEventListener('pause', () => {
          if (this.#request && audio.paused) this.#lost(!audio.error);
        });
        audio.addEventListener('error', () => {
          if (this.#request && audio.error) this.#lost();
        });
        // Android may restart the element when a transient interruption ends.
        const restarted = () => {
          if (this.#request || audio.paused) return;
          const resume = this.#resume;
          this.#resume = undefined;
          if (!resume || audio.error) return audio.pause();
          this.#request = {};
          resume();
        };
        audio.addEventListener('play', restarted);
        audio.addEventListener('playing', restarted);
        this.#audio = audio;
      }
      const request = (this.#request = {});
      void this.#audio.play().catch(() => {
        if (request === this.#request) this.#lost();
      });
    } catch {
      this.#lost();
    }
  }

  #lost(interrupted = false) {
    this.#request = undefined;
    const resume = this.lost();
    if (interrupted) this.#resume = resume;
  }

  pause() {
    this.#resume = undefined;
    this.#request = undefined;
    this.#audio?.pause();
    try {
      this.#restore?.();
    } catch {
      // The browser may have revoked access since the gesture.
    }
    this.#restore = undefined;
  }

  dispose() {
    this.pause();
    this.#audio?.removeAttribute('src');
    this.#audio?.load();
    if (this.#url) URL.revokeObjectURL(this.#url);
    this.#audio = undefined;
    this.#url = undefined;
  }
}
