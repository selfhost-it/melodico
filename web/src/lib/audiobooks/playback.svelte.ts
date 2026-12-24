import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { getBook, saveProgress } from './api';
import { BookTransport } from './transport.svelte';
import { ProgressWrites } from './progress';
import { BookPreferences } from './book-prefs';
import type { Audiobook, AudiobookDetail } from './types';
import { chapterAt, destination, type BookMove } from './navigation';

/** Book time in ms. Native playback time is local to the file, or to the transcoded excerpt. */
export class BookPlayer {
  detail = $state.raw<AudiobookDetail | null>(null);
  position = $state(0);
  playing = $state(false);
  preferences = $state.raw(new BookPreferences());
  speed = $derived(this.detail ? this.preferences.speedFor(this.detail.book) : 1);
  onemptied?: () => void;
  onstart?: () => void;

  #transport: BookTransport;
  #writes: ProgressWrites;
  #timer?: ReturnType<typeof setInterval>;
  #dirty = false;
  #pending?: { id: number; controller: AbortController };

  constructor(
    make = () => new Audio(),
    save = saveProgress,
    head: typeof fetch = (url, init) => fetch(url, init)
  ) {
    this.#transport = new BookTransport(make, head);
    this.#writes = new ProgressWrites(save, (id, at) => {
      if (this.detail?.book.id === id && this.position === at && this.playing) this.#dirty = true;
    });
  }

  get audio() {
    return this.#transport.audio;
  }

  get chapter() {
    return this.detail ? chapterAt(this.detail, this.position) : undefined;
  }

  setAllowed(allowed: boolean) {
    this.#writes.setAllowed(allowed);
    if (!allowed) {
      this.#cancelLoad();
      this.#close();
      this.#transport.reset();
      this.preferences = new BookPreferences();
    }
  }

  move(move: BookMove) {
    if (!this.detail) return;
    const at = destination(this.detail, this.position, move, this.preferences.skips);
    if (at !== undefined && at !== this.position) this.seek(at);
  }

  setSpeed(rate: number, book = this.detail?.book) {
    if (!book) return;
    this.preferences.remember(book.id, rate);
    if (this.detail?.book.id === book.id) this.#transport.setSpeed(this.speed);
  }

  setVolume(value: number) {
    this.#transport.setVolume(value);
  }

  #cancelLoad() {
    this.#pending?.controller.abort();
    this.#pending = undefined;
  }

  /** A slow detail request cannot override another source, a pause or sign-out. */
  async load(id: number, position?: number, accept?: (book: Audiobook) => boolean) {
    if (this.#writes.disabled) return;
    this.#cancelLoad();
    const pending = (this.#pending = { id, controller: new AbortController() });
    const { signal } = pending.controller;
    this.#transport.prepare();
    try {
      // A pause may still be saving. When resuming, read the latest position across devices.
      if (position === undefined) await this.settled();
      if (signal.aborted) return;
      const detail = await getBook(id, signal);
      if (signal.aborted || (accept && !accept(detail.book))) return;
      this.#pending = undefined;
      this.play(detail, position);
    } catch {
      if (!signal.aborted) toast(m.book_failed());
    } finally {
      if (this.#pending === pending) this.#pending = undefined;
    }
  }

  play(detail: AudiobookDetail, position?: number) {
    if (this.#writes.disabled) return;
    this.#cancelLoad();
    const sameBook = this.detail?.book.id === detail.book.id;
    if (!sameBook) void this.stop();
    this.detail = detail;
    this.onstart?.();
    // An explicit bookmark or skip to the end stays there.
    if (position !== undefined && position >= detail.book.duration_ms) return this.seek(position);
    const { progress, duration_ms } = detail.book;
    // Automatic completion can mark a paused book finished before playback reaches the end.
    let saved = progress?.position_ms ?? 0;
    if (progress?.finished) saved = sameBook ? this.position : 0;
    if (saved >= duration_ms) saved = 0;
    this.position = Math.max(0, Math.round(position ?? saved));
    this.playing = true;
    // Save an explicit chapter selection once the audio has actually started.
    this.#open(sameBook && position !== undefined && this.chapter?.start_ms === position);
  }

  toggle() {
    if (this.playing) this.pause();
    else return this.resume();
  }

  resume() {
    if (this.detail && !this.playing) return this.load(this.detail.book.id);
  }

  pause() {
    this.#cancelLoad();
    if (!this.playing) return;
    this.#transport.readPosition();
    this.playing = false;
    this.#release();
    this.flush();
  }

  seek(ms: number) {
    if (!this.detail || !Number.isFinite(ms)) return;
    this.#cancelLoad();
    this.position = Math.max(0, Math.min(this.detail.book.duration_ms, Math.round(ms)));
    this.#dirty = true;
    if (this.position === this.detail.book.duration_ms) {
      // Keep the explicit end position instead of sampling the previous stream on pause.
      this.playing = false;
      this.#release();
    } else if (this.playing) this.#open();
    if (!this.playing) this.flush();
  }

  stop() {
    this.#cancelLoad();
    this.flush();
    this.#close();
    return this.settled();
  }

  #close() {
    this.playing = false;
    this.#release();
    this.#dirty = false;
    this.detail = null;
    this.position = 0;
  }

  disconnect() {
    void this.stop();
    this.#transport.reset();
  }

  settled() {
    return this.#writes.settled();
  }

  mark(id: number, at: number | null) {
    if (this.#writes.disabled) return;
    if (this.#pending?.id === id) this.#cancelLoad();
    if (this.detail?.book.id === id) this.#close();
    return this.#writes.mark(id, at);
  }

  /** Only a changed position can overwrite another device's progress. */
  flush(immediate = false) {
    this.#transport.readPosition();
    if (this.detail && this.#dirty) {
      this.#dirty = false;
      this.#writes.queue(this.detail.book.id, this.position, immediate);
    }
    if (immediate) this.#writes.drain();
  }

  #release() {
    clearInterval(this.#timer);
    this.#timer = undefined;
    this.#transport.release(this.onemptied);
  }

  #open(saveChapter = false) {
    const chapter = this.chapter;
    const detail = this.detail;
    if (!chapter || !detail) {
      this.pause();
      toast(m.book_failed());
      return;
    }
    const start = this.position;
    this.#transport.open(detail, chapter, start, {
      speed: () => this.speed,
      playing: () => {
        this.preferences.remember(detail.book.id, this.speed);
        if (saveChapter) {
          saveChapter = false;
          this.#writes.queue(detail.book.id, start);
        }
        this.#dirty = true;
        this.#timer ??= setInterval(() => this.flush(), 15000);
      },
      position: (at) => {
        if (this.position !== at) {
          this.position = at;
          this.#dirty = true;
        }
      },
      pause: () => this.pause(),
      ended: (fileEnd) => {
        this.position = fileEnd;
        this.#dirty = true;
        if (fileEnd < detail.book.duration_ms) this.#open();
        else this.pause();
      }
    });
  }
}
