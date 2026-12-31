import { diagnosing } from '../diagnostics/active';
import type { Command } from '../diagnostics/meter';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { getBook, saveProgress } from './api';
import { BookTransport } from './transport.svelte';
import { ProgressWrites } from './progress';
import { BookPreferences } from './book-prefs';
import type { Audiobook, AudiobookDetail } from './types';
import { chapterAt, destination, pointInFile, type BookMove } from './navigation';

/** How long the undo of a chapter stays on offer. */
export const UNDO_MS = 6000;

/** Book time in ms. Native playback time is local to the file, or to the transcoded excerpt. */
export class BookPlayer {
  detail = $state.raw<AudiobookDetail | null>(null);
  position = $state(0);
  playing = $state(false);
  preferences = $state.raw(new BookPreferences());
  speed = $derived(this.detail ? this.preferences.speedFor(this.detail.book) : 1);
  onemptied?: () => void;
  onloadstart?: () => void;
  onstart?: () => void;

  #transport: BookTransport;
  #writes: ProgressWrites;
  #timer?: ReturnType<typeof setInterval>;
  #dirty = false;
  /** Set while saves wait for the undo of a jump to go. */
  #held?: ReturnType<typeof setTimeout>;
  #pending?: { id: number; controller: AbortController };

  constructor(
    make = () => new Audio(),
    save = saveProgress,
    head: typeof fetch = (url, init) => fetch(url, init)
  ) {
    this.#transport = new BookTransport(make, head);
    this.#writes = new ProgressWrites(
      save,
      (id, at, again) => {
        if (this.detail?.book.id !== id || this.position !== at) return;
        if (!this.playing && !again) return;
        this.#dirty = true;
        this.#tick();
      },
      (id) => {
        if (this.detail?.book.id !== id || !this.playing) return;
        this.playing = false;
        this.#release();
        this.#dirty = false;
        toast(m.book_elsewhere());
      }
    );
  }

  get audio() {
    return this.#transport.audio;
  }

  get chapter() {
    return this.detail ? chapterAt(this.detail, this.position) : undefined;
  }

  /** The open book is at its end, by the times it had at Play. */
  get #reached() {
    return !!this.detail && this.position >= this.detail.book.duration_ms;
  }

  setAllowed(allowed: boolean) {
    this.#writes.setAllowed(allowed);
    if (!allowed) {
      this.cancelLoad();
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

  cancelLoad() {
    if (this.#pending) diagnosing()?.rejectBook('cancelled');
    this.#pending?.controller.abort();
    this.#pending = undefined;
  }

  /** A slow detail request cannot override another source, a pause or sign-out. */
  async load(id: number, position?: number, accept?: (book: Audiobook) => boolean) {
    if (this.#writes.disabled) return;
    this.onloadstart?.();
    this.cancelLoad();
    // While saves wait, only this player knows where the book is. From its end Play starts it over.
    if (this.#held && this.detail?.book.id === id && !this.#reached) position ??= this.position;
    const pending = (this.#pending = { id, controller: new AbortController() });
    diagnosing()?.requestBook();
    const { signal } = pending.controller;
    this.#transport.prepare();
    try {
      // A pause may still be saving, or have failed to. When resuming, read the latest position
      // across devices.
      if (position === undefined) {
        await this.settled();
        // A pause can fail while Play waits for its answer. Retry before reading the old point.
        if (!signal.aborted && !this.playing && this.#dirty && !this.#held) {
          this.flush();
          await this.settled();
          if (this.#dirty && this.detail?.book.id === id) {
            if (!signal.aborted) {
              diagnosing()?.rejectBook('failed');
              toast(m.book_failed());
            }
            return;
          }
        }
      }
      if (signal.aborted) return;
      const detail = await getBook(id, signal);
      if (signal.aborted || (accept && !accept(detail.book))) return;
      this.#pending = undefined;
      this.#play(detail, position);
    } catch {
      if (!signal.aborted) {
        diagnosing()?.rejectBook('failed');
        toast(m.book_failed());
      }
    } finally {
      if (this.#pending === pending) {
        diagnosing()?.rejectBook('cancelled');
        this.#pending = undefined;
      }
    }
  }

  play(detail: AudiobookDetail, position?: number) {
    if (this.#writes.disabled) return;
    this.cancelLoad();
    // A direct selection such as a bookmark skips load() and its detail request.
    diagnosing()?.requestBook();
    this.#play(detail, position);
  }

  #play(detail: AudiobookDetail, position?: number) {
    const sameBook = this.detail?.book.id === detail.book.id;
    const { progress, duration_ms } = detail.book;
    // While files are missing, a place or a bookmark in them reads as the end of the book.
    // Nothing plays from there, and saving that end would replace the place the server keeps.
    const atEnd = !!progress && progress.position_ms >= duration_ms;
    const kept = atEnd && !progress.finished;
    if (!progress?.finished && (position === undefined ? kept : position >= duration_ms)) {
      if (kept && sameBook) this.#close();
      diagnosing()?.rejectBook('failed');
      toast(m.book_place_missing());
      return;
    }
    // Finished on another device: this Play shows the end, and only the next one starts over.
    if (position === undefined && sameBook && atEnd && !this.#reached) {
      this.detail = detail;
      diagnosing()?.rejectBook('cancelled');
      this.position = duration_ms;
      this.#dirty = false;
      toast(m.book_elsewhere());
      return;
    }
    // In an open book an undo goes back to the place in the player, not to the one read at Play. The
    // undo of an earlier jump may still be there.
    const undoToEnd = sameBook ? this.#reached || !!this.#held : atEnd;
    if (!sameBook) void this.stop();
    this.detail = detail;
    // Only a resume during the undo window carries an unsaved position into the new stream.
    if (!this.#held || position !== this.position) this.#dirty = false;
    this.#writes.gesture();
    clearTimeout(this.#held);
    this.#held = undefined;
    // A return to the end of a finished book stays there.
    if (position !== undefined && position >= duration_ms) {
      diagnosing()?.rejectBook('cancelled');
      this.onstart?.();
      return this.seek(position);
    }
    // Automatic completion can mark a paused book finished before playback reaches the end.
    let saved = progress?.position_ms ?? 0;
    if ((progress?.finished && !sameBook) || saved >= duration_ms) saved = 0;
    this.position = Math.max(0, Math.round(position ?? saved));
    this.observeBook(this.position ? 'resume' : 'play');
    this.onstart?.();
    this.playing = true;
    // An undo back to the end can only keep the place the server has, which may be in missing files:
    // saves wait until it is gone, and a book closed sooner saves nothing. The undo is offered after
    // this call, hence one second more.
    if (undoToEnd && position !== undefined)
      this.#held = setTimeout(() => {
        this.#held = undefined;
        this.flush();
      }, UNDO_MS + 1000);
    this.#open();
  }

  observeBook(command: Command = 'attach') {
    if (command === 'attach' && !this.playing) return;
    diagnosing()?.begin(
      'audiobook',
      command,
      () => {
        const position = this.#transport.timeline;
        if (position === undefined || !this.detail) return;
        return {
          position,
          rate: this.speed,
          chapter: chapterAt(this.detail, position * 1000)?.idx
        };
      },
      this.position / 1000
    );
  }

  toggle() {
    if (this.playing) this.pause();
    else return this.resume();
  }

  resume() {
    if (this.detail && !this.playing) return this.load(this.detail.book.id);
  }

  pause() {
    this.cancelLoad();
    if (!this.playing) return;
    this.#transport.readPosition();
    this.playing = false;
    this.#release();
    this.flush();
  }

  seek(ms: number) {
    if (!this.detail || !Number.isFinite(ms)) return;
    this.cancelLoad();
    this.#writes.gesture();
    this.position = Math.max(0, Math.min(this.detail.book.duration_ms, Math.round(ms)));
    this.#dirty = true;
    if (this.position === this.detail.book.duration_ms) {
      // Keep the explicit end position instead of sampling the previous stream on pause.
      this.playing = false;
      this.#release();
    } else if (this.playing) {
      this.observeBook('seek');
      this.#open();
    }
    if (!this.playing) this.flush();
  }

  stop() {
    this.cancelLoad();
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
    if (this.#pending?.id === id) this.cancelLoad();
    if (this.detail?.book.id === id) this.#close();
    return this.#writes.mark(id, at);
  }

  /** Only a changed position can overwrite another device's progress. */
  flush(immediate = false) {
    this.#transport.readPosition();
    if (this.detail && this.#dirty && !this.#held) {
      this.#dirty = false;
      const at = { position: this.position, file: pointInFile(this.detail, this.position) };
      this.#writes.queue(this.detail.book.id, at, immediate);
    }
    if (immediate) this.#writes.drain();
  }

  /** Saves every 15 s of playback, and tries a failed save again after a pause. */
  #tick() {
    this.#timer ??= setInterval(() => {
      if (!this.playing) {
        clearInterval(this.#timer);
        this.#timer = undefined;
      }
      this.flush();
    }, 15000);
  }

  #release() {
    diagnosing()?.stop('audiobook');
    clearInterval(this.#timer);
    this.#timer = undefined;
    this.#transport.release(this.onemptied);
  }

  /** `chosen`: a point the user asked for, not the next file of the book. */
  #open(chosen = true) {
    const chapter = this.chapter;
    const detail = this.detail;
    if (!chosen) this.observeBook('advance');
    if (!chapter || !detail) {
      diagnosing()?.stop('audiobook', true);
      this.pause();
      toast(m.book_failed());
      return;
    }
    this.#transport.open(detail, chapter, this.position, {
      speed: () => this.speed,
      playing: () => {
        this.preferences.remember(detail.book.id, this.speed);
        // Saved once the audio has actually started, so this device is the one in use at once.
        if (chosen) {
          chosen = false;
          this.#dirty = true;
          this.flush();
        }
        this.#tick();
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
        if (fileEnd < detail.book.duration_ms) this.#open(false);
        else this.pause();
      }
    });
  }
}
