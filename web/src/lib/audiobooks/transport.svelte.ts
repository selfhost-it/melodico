import { diagnosing } from '../diagnostics/active';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { DECODE_ERROR, Recovery, Silence, TIMEOUT } from '../player/recovery';
import { streamQuery, support } from '../player/stream';
import { moveTo } from '../player/slot';
import type { AudiobookChapter, AudiobookDetail } from './types';

type Playback = {
  speed(): number;
  playing(): void;
  position(at: number): void;
  pause(): void;
  ended(fileEnd: number): void;
};

/** Owns the audio element, its stream negotiation and its file-relative clock. */
export class BookTransport {
  audio = $state.raw<HTMLAudioElement>();
  #baseSeconds = 0;
  #read?: () => void;
  #prepared?: HTMLAudioElement;
  #volume = 1;
  #events?: AbortController;
  #recovery: Recovery;
  #silence = new Silence();
  #emptied?: AbortController;

  constructor(
    private make: () => HTMLAudioElement,
    private request: typeof fetch
  ) {
    this.#recovery = new Recovery(request);
  }

  /** Let Safari admit the element in the gesture, before a detail or stream HEAD request. */
  prepare() {
    if (this.#prepared) return;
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

  setSpeed(rate: number) {
    if (this.audio) {
      // Changing src resets playbackRate to defaultPlaybackRate, including between files.
      this.audio.preservesPitch = true;
      this.audio.defaultPlaybackRate = rate;
      this.audio.playbackRate = rate;
    }
  }

  get timeline() {
    const audio = this.audio;
    if (!audio || !this.#read || audio.seeking || audio.error || audio.paused) return;
    return this.#baseSeconds + audio.currentTime;
  }

  readPosition() {
    this.#read?.();
  }

  reset() {
    this.#prepared = undefined;
    this.#emptied?.abort();
    this.#emptied = undefined;
  }

  #cancel() {
    this.#events?.abort();
    this.#events = undefined;
    this.#read = undefined;
    this.#silence.stop();
    this.#recovery.stop();
  }

  release(onemptied?: () => void) {
    this.#cancel();
    if (this.audio) {
      this.audio.pause();
      if (onemptied) {
        const { signal } = (this.#emptied ??= new AbortController());
        this.audio.addEventListener('emptied', onemptied, { once: true, signal });
      }
      this.audio.removeAttribute('src');
      this.audio.load();
      this.audio = undefined;
    }
  }

  open(detail: AudiobookDetail, chapter: AudiobookChapter, position: number, playback: Playback) {
    if (!this.audio && position) this.prepare();
    const audio = this.audio ?? this.#prepared ?? this.make();
    this.#prepared = undefined;
    this.#cancel();
    audio.pause();
    this.audio = audio;
    audio.volume = this.#volume;
    this.#silence.reset();
    const fileStart = chapter.start_ms - chapter.file_offset_ms;
    const fileEnd =
      detail.chapters.find((c) => c.idx > chapter.idx && c.file_id !== chapter.file_id)?.start_ms ??
      detail.book.duration_ms;
    const base = `/api/audiobooks/${detail.book.id}/files/${chapter.file_id}/stream?`;
    const formats = support(audio);
    const url = base + streamQuery(formats);
    const fail = () => {
      diagnosing()?.stop('audiobook', true);
      this.#read = undefined;
      playback.pause();
      toast(m.book_failed());
    };

    // The same playback callbacks survive every attempt. A retry is never a new Play.
    const recover = async (broken = false, retryAfter = 0) => {
      diagnosing()?.retry('audiobook', position / 1000);
      const current = this.#events;
      current?.abort();
      this.#read = undefined;
      this.#silence.stop();
      audio.pause();
      audio.removeAttribute('src');
      audio.load();
      const found = await this.#recovery.find(url, retryAfter);
      if (!found || this.#events !== current) return;
      if (!found.kind || (broken && !found.waited)) return fail();
      start(found.kind !== 'original', !found.waited);
    };

    const start = (transcoded: boolean, retried = false) => {
      const { signal } = (this.#events = new AbortController());
      const seconds = Math.max(0, position - fileStart) / 1000;
      const offset = transcoded ? seconds : 0;
      this.#baseSeconds = fileStart / 1000 + offset;
      const meter = diagnosing();
      if (meter) meter.audiobook.source_opens++;
      audio.src = base + streamQuery(formats, offset);
      this.setSpeed(playback.speed());
      if (seconds > offset) moveTo(audio, seconds, signal);
      const read = () => {
        if (signal.aborted || audio.seeking || audio.error) return;
        // A failed element can return to zero. Only a new open can move backwards.
        const at = fileStart + Math.round((offset + audio.currentTime) * 1000);
        position = Math.max(position, Math.min(fileEnd, at));
        playback.position(position);
      };
      const watch = () => this.#silence.watch(audio, () => void recover());
      const error = () => void recover(retried || audio.error?.code === DECODE_ERROR);
      audio.addEventListener(
        'playing',
        () => {
          retried = false;
          this.#silence.reset();
          watch();
          diagnosing()?.bookPlaying(this.#baseSeconds + audio.currentTime);
          playback.playing();
          this.#read = read;
        },
        { signal }
      );
      audio.addEventListener('progress', watch, { signal });
      audio.addEventListener(
        'timeupdate',
        () => {
          this.#read?.();
          watch();
        },
        { signal }
      );
      audio.addEventListener(
        'pause',
        () => {
          if (audio.paused && !audio.error && !audio.ended && this.#read) playback.pause();
        },
        { signal }
      );
      audio.addEventListener('error', error, { signal });
      audio.addEventListener(
        'ended',
        () => {
          this.#read = undefined;
          playback.ended(fileEnd);
        },
        { signal }
      );
      watch();
      audio.play().catch((e: DOMException) => {
        if (signal.aborted) return;
        if (e.name === 'NotAllowedError') fail();
        else error();
      });
    };
    if (position <= fileStart) return start(false);
    const { signal } = (this.#events = new AbortController());
    void this.request(url, {
      method: 'HEAD',
      signal: AbortSignal.any([signal, AbortSignal.timeout(TIMEOUT)])
    })
      .then((response) => {
        if (signal.aborted) return;
        const kind = response.headers.get('X-Melodico-Stream');
        if (!response.ok || !kind) {
          const wait =
            response.status === 503 ? Number(response.headers.get('Retry-After')) * 1000 : 0;
          return recover(false, wait);
        }
        start(kind !== 'original');
      })
      .catch(() => {
        if (!signal.aborted) void recover();
      });
  }
}
