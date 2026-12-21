import { wanted, type Playback } from './playback';
import { AudioFocus } from './audio-focus';
import { Elements } from './elements';
import { Graph } from './graph';
import type { EngineOptions } from './engine-types';

export const VOLUME_KEY = 'melodico.volume';

/** The music player's persistent level and mute switch, shared by every voice. */
export abstract class Output {
  protected focus: AudioFocus;
  onemptied?: () => void;
  volume = $state(1);
  muted = $state(false);
  protected graph: Graph;
  protected elements: Elements;
  #storage: EngineOptions['storage'];

  constructor({
    context,
    create,
    fetch,
    quality,
    storage = globalThis.localStorage
  }: EngineOptions) {
    this.focus = new AudioFocus(() => this.interrupted(), create);
    this.#storage = storage;
    this.elements = new Elements(create, fetch, quality);
    for (const { audio } of [this.elements.current, this.elements.spare])
      audio.addEventListener('emptied', () => this.onemptied?.());
    this.graph = new Graph(() => {
      for (const slot of [this.elements.current, this.elements.spare])
        slot.gain = this.graph.voice(slot.audio);
      this.#applyVolume(this.volume);
      this.connected();
    }, context);
    const saved = parseFloat(storage?.getItem(VOLUME_KEY) ?? '');
    this.#applyVolume(saved >= 0 && saved <= 1 ? saved : 1);
  }

  protected unlock(prefs: Playback, buffered: boolean) {
    this.focus.playback();
    if (wanted(prefs) || this.graph.context) this.graph.unlock();
    if (this.graph.context && (prefs.gapless || buffered)) this.focus.start();
    this.elements.unlock();
  }

  protected abstract connected(): void;
  protected abstract interrupted(): (() => void) | undefined;
  get output() {
    return this.graph.output;
  }
  dispose() {
    this.focus.dispose();
    this.graph.close();
  }

  setVolume(volume: number): void {
    this.muted = false;
    this.#applyVolume(Math.min(Math.max(volume, 0), 1));
    try {
      this.#storage?.setItem(VOLUME_KEY, String(this.volume));
    } catch {
      // A browser that keeps nothing (private mode, full storage): the volume lasts for the page.
    }
  }

  setMuted(muted: boolean): void {
    this.muted = muted;
    this.#applyVolume(this.volume);
  }

  #applyVolume(volume: number): void {
    this.volume = volume;
    const level = this.muted ? 0 : volume;
    if (this.elements.current.gain) {
      this.graph.set(this.graph.output!, level);
      this.elements.volume(1);
    } else this.elements.volume(level);
  }
}
