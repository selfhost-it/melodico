import { SvelteMap } from 'svelte/reactivity';
import type { Prefs } from '../shell/session';
import type { Audiobook } from './types';

export const speeds = [0.8, 1, 1.2, 1.5, 2] as const;
export const defaultSkips = { back: 15, forward: 30 };
type Settings = Pick<Prefs, 'book_speed' | 'book_skip_back' | 'book_skip_forward'>;

function valid(rate: number) {
  return speeds.some((speed) => speed === rate);
}

/** The account defaults follow Settings. A book keeps the speed it started with in this browser. */
export class BookPreferences {
  #rates = new SvelteMap<number, number>();

  constructor(
    private user?: number,
    private settings: () => Settings | undefined = () => undefined
  ) {}

  get skips() {
    const prefs = this.settings();
    return prefs ? { back: prefs.book_skip_back, forward: prefs.book_skip_forward } : defaultSkips;
  }

  #key(id: number) {
    return `melodico.book.speed.${this.user}.${id}`;
  }

  speedFor(book: Audiobook): number {
    const rate = this.#rates.get(book.id);
    if (rate !== undefined) return rate;
    if (this.user !== undefined) {
      try {
        const saved = Number(localStorage.getItem(this.#key(book.id)));
        if (valid(saved)) return saved;
      } catch {
        // Storage can be disabled. The in-memory choices still work.
      }
    }
    return this.settings()?.book_speed ?? 1;
  }

  remember(id: number, rate: number) {
    if (!valid(rate) || this.#rates.get(id) === rate) return;
    this.#rates.set(id, rate);
    if (this.user === undefined) return;
    try {
      localStorage.setItem(this.#key(id), String(rate));
    } catch {
      // The session keeps the speed even when the browser refuses the write.
    }
  }
}
