import { SvelteMap } from 'svelte/reactivity';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { streamQuery, support } from '../player/stream';
import { moveTo } from '../player/slot';
import { getBook, markProgress, refreshBooks, saveProgress } from './api';
import { BookPreferences } from './book-prefs';
import type { Audiobook, AudiobookDetail } from './types';
import { chapterAt, destination, type BookMove } from './navigation';

/** Book time in ms. Native playback time is local to the file, or to the transcoded excerpt. */
export class BookPlayer {
  detail = $state.raw<AudiobookDetail | null>(null);
  position = $state(0);
  playing = $state(false);
  audio = $state.raw<HTMLAudioElement>();
  get chapter() {
    return this.detail ? chapterAt(this.detail, this.position) : undefined;
  }
  #session = new AbortController();
  preferences = $state.raw(new BookPreferences());
  speed = $derived(this.detail ? this.preferences.speedFor(this.detail.book) : 1);
  onemptied?: () => void;

  setAllowed(allowed: boolean) {
    if (allowed) {
      if (this.#session.signal.aborted) this.#session = new AbortController();
    } else {
      this.#session.abort();
      this.#saving = Promise.resolve();
      this.#prepared = undefined;
      this.#queued.clear();
      this.#dirty = false;
      this.#read = undefined;
      void this.stop();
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
    if (this.detail?.book.id === book.id) this.#applySpeed();
  }

  #applySpeed() {
    if (this.audio) {
      const rate = this.speed;
      // Changing src resets playbackRate to defaultPlaybackRate, including between files.
      this.audio.preservesPitch = true;
      this.audio.defaultPlaybackRate = rate;
      this.audio.playbackRate = rate;
    }
  }

  onstart?: () => void;
  #prepared?: HTMLAudioElement;
  #volume = 1;
  #timer?: ReturnType<typeof setInterval>;
  #dirty = false;
  #saving = Promise.resolve();
  #queued = new SvelteMap<number, number>();
  #read?: () => void;
  #events?: AbortController;
  #pending?: { id: number; controller: AbortController };

  constructor(
    private make = () => new Audio(),
    private save = saveProgress,
    private head: typeof fetch = (url, init) => fetch(url, init)
  ) {}

  /** Let Safari admit the element in the gesture, before a detail or stream HEAD request. */
  #prepare() {
    if (this.#session.signal.aborted || this.#prepared) return;
    const audio = (this.#prepared = this.make());
    if (!audio.readyState) {
      audio.play().catch(() => {});
      audio.pause();
    }
  }

  setVolume(value: number) {
    this.#volume = value;
    if (this.audio) this.audio.volume = value;
  }

  #cancelLoad() {
    this.#pending?.controller.abort();
    this.#pending = undefined;
  }

  /** A slow detail request cannot override another source, a pause or sign-out. */
  async load(id: number, position?: number, accept?: (book: Audiobook) => boolean) {
    if (this.#session.signal.aborted) return;
    this.#cancelLoad();
    const pending = (this.#pending = { id, controller: new AbortController() });
    const { signal } = pending.controller;
    this.#prepare();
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
    if (this.#session.signal.aborted) return;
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
    this.#read?.();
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
      this.#read = undefined;
      this.pause();
    } else if (this.playing) this.#open();
    if (!this.playing) this.flush();
  }

  stop() {
    this.#cancelLoad();
    this.flush();
    this.#close();
    return this.#saving;
  }

  #close() {
    this.playing = false;
    this.#release();
    this.#dirty = false;
    this.detail = null;
    this.position = 0;
  }

  settled() {
    return this.#saving;
  }

  mark(id: number, at: number | null) {
    if (this.#session.signal.aborted) return;
    if (this.#pending?.id === id) this.#cancelLoad();
    if (this.detail?.book.id === id) this.#close();
    // A flush on pagehide can bypass the queue. Drop pending positions and serialize
    // this explicit change after every save already dispatched, including keepalives.
    this.#queued.delete(id);
    const { signal } = this.#session;
    const saved = this.#saving.then(async () => {
      if (signal.aborted) return;
      try {
        await markProgress(id, at, signal);
        return true;
      } catch {
        if (!signal.aborted) toast(m.book_save_failed());
      }
    });
    // Only the menu waits for the new order. Playback and later saves need just the write.
    this.#saving = saved.then(() => {});
    return saved.then((ok) => (ok && !signal.aborted ? refreshBooks() : undefined));
  }

  #queue(id: number, position: number) {
    const { signal } = this.#session;
    this.#queued.set(id, position);
    this.#saving = this.#saving.then(() => this.#send(id, false, signal));
  }

  /** Only a changed position can overwrite another device's progress. */
  flush(keepalive = false) {
    this.#read?.();
    if (this.detail && this.#dirty) {
      this.#dirty = false;
      const id = this.detail.book.id;
      if (keepalive) this.#queued.set(id, this.position);
      else this.#queue(id, this.position);
    }
    // A pause or stop may have queued the last position behind an earlier PUT. At pagehide
    // dispatch it immediately, even if the player already released the book.
    if (keepalive && this.#queued.size) {
      const sends = Array.from(this.#queued.keys(), (id) => this.#send(id, true));
      this.#saving = Promise.all([this.#saving, ...sends]).then(() => {});
    }
  }

  async #send(id: number, keepalive: boolean, signal = this.#session.signal) {
    if (signal.aborted) return;
    const at = this.#queued.get(id);
    if (at === undefined) return;
    this.#queued.delete(id);
    try {
      await this.save(id, at, keepalive, signal);
    } catch {
      if (signal.aborted) return;
      if (this.detail?.book.id === id && this.position === at && this.playing) this.#dirty = true;
      toast(m.book_save_failed());
    }
  }

  #release() {
    this.#events?.abort();
    this.#read = undefined;
    clearInterval(this.#timer);
    this.#timer = undefined;
    if (this.audio) {
      this.audio.pause();
      this.audio.addEventListener('emptied', () => this.onemptied?.(), { once: true });
      this.audio.removeAttribute('src');
      this.audio.load();
      this.audio = undefined;
    }
  }

  #open(saveChapter = false) {
    const chapter = this.chapter;
    const detail = this.detail;
    if (!chapter || !detail) {
      this.pause();
      toast(m.book_failed());
      return;
    }
    if (!this.audio && this.position) this.#prepare();
    const audio = this.audio ?? this.#prepared ?? this.make();
    this.#prepared = undefined;
    this.#events?.abort();
    this.#read = undefined;
    audio.pause();
    this.audio = audio;
    audio.volume = this.#volume;
    const { signal } = (this.#events = new AbortController());
    const fileStart = chapter.start_ms - chapter.file_offset_ms;
    const fileEnd =
      detail.chapters.find((c) => c.idx > chapter.idx && c.file_id !== chapter.file_id)?.start_ms ??
      detail.book.duration_ms;
    const startPosition = this.position;
    const seconds = Math.max(0, startPosition - fileStart) / 1000;
    const base = `/api/audiobooks/${detail.book.id}/files/${chapter.file_id}/stream?`;
    const formats = support(audio);
    const fail = () => {
      if (signal.aborted) return;
      this.pause();
      toast(m.book_failed());
    };
    const start = (transcoded: boolean) => {
      if (signal.aborted) return;
      const offset = transcoded ? seconds : 0;
      audio.src = base + streamQuery(formats, offset);
      this.#applySpeed();
      if (seconds > offset) moveTo(audio, seconds);
      const read = () => {
        if (!this.playing || signal.aborted || audio.seeking) return;
        const at = Math.min(
          fileEnd,
          Math.max(0, fileStart + Math.round((offset + audio.currentTime) * 1000))
        );
        if (this.position !== at) {
          this.position = at;
          this.#dirty = true;
        }
      };
      audio.addEventListener(
        'playing',
        () => {
          this.preferences.remember(detail.book.id, this.speed);
          if (saveChapter) {
            saveChapter = false;
            this.#queue(detail.book.id, startPosition);
          }
          this.#read = read;
          this.#dirty = true;
          this.#timer ??= setInterval(() => this.flush(), 15000);
        },
        { signal }
      );
      audio.addEventListener('timeupdate', () => this.#read?.(), { signal });
      audio.addEventListener(
        'pause',
        () => {
          if (audio.paused && !audio.ended && this.#read) this.pause();
        },
        { signal }
      );
      audio.addEventListener('error', fail, { signal });
      audio.addEventListener(
        'ended',
        () => {
          this.#read = undefined;
          this.position = fileEnd;
          this.#dirty = true;
          if (fileEnd < detail.book.duration_ms) this.#open();
          else this.pause();
        },
        { signal }
      );
      audio.play().catch(fail);
    };
    if (!seconds) return start(false);
    void this.head(base + streamQuery(formats), { method: 'HEAD', signal })
      .then((response) => {
        const kind = response.headers.get('X-Melodico-Stream');
        if (!response.ok || !kind) return fail();
        start(kind !== 'original');
      })
      .catch(fail);
  }
}

const instance = new BookPlayer();
export function appBook() {
  return instance;
}

export function connectBook(
  player: { playing: boolean; pause(): void; engine: { volume: number; muted: boolean } },
  radio: { stop(): void; expanded: boolean; onstart?: () => void },
  book = appBook()
) {
  const start = radio.onstart;
  radio.onstart = () => {
    void book.stop();
    start?.();
  };
  book.onstart = () => {
    if (player.playing) player.pause();
    radio.stop();
    radio.expanded = false;
  };
  const stop = $effect.root(() => {
    $effect(() => book.setVolume(player.engine.muted ? 0 : player.engine.volume));
  });
  const hide = () => book.flush(true);
  const hidden = () => {
    if (document.visibilityState === 'hidden') hide();
  };
  document.addEventListener('visibilitychange', hidden);
  addEventListener('pagehide', hide);
  return () => {
    stop();
    document.removeEventListener('visibilitychange', hidden);
    removeEventListener('pagehide', hide);
    radio.onstart = start;
    book.onstart = undefined;
    void book.stop();
  };
}
