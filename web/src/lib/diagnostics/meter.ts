export type Medium = 'music' | 'audiobook' | 'radio';
export type Command = 'play' | 'resume' | 'advance' | 'seek' | 'attach' | 'retune' | 'manual-retry';
export type Reading = {
  position: number;
  chapter?: number;
  rate?: number;
  mode?: 'element' | 'buffer';
  suspended?: boolean;
};
type Result = 'success' | 'failed' | 'cancelled' | 'timeout' | 'interrupted';

export const SAMPLE_MS = 250;
const MAX_INTERVAL = 1.25;
const STALL = 1;
const TIMEOUT = 30;

export function outcomes() {
  return { success: 0, failed: 0, cancelled: 0, timeout: 0, interrupted: 0 };
}

export function seconds() {
  return { count: 0, sum: 0 };
}

export function add(metric: ReturnType<typeof seconds>, duration: number) {
  metric.count++;
  metric.sum += duration;
}

function totals() {
  return {
    start_attempts: 0,
    start_result: outcomes(),
    start_seconds: seconds(),
    resume_start_seconds: seconds(),
    transition_seconds: seconds(),
    seek_seconds: seconds(),
    source_switch_seconds: seconds(),
    playing_seconds: 0,
    rebuffer_events: 0,
    rebuffer_seconds: 0,
    recovery_attempts: 0,
    recovery_seconds: seconds(),
    recovery_result: outcomes(),
    fatal_errors: 0
  };
}

type Active = {
  medium: Medium;
  read: () => Reading | undefined;
  pending?: Command;
  commandAt: number;
  chapter?: number;
  target?: number;
  playingAt?: number;
  switched: boolean;
  position: number;
  progressed: boolean;
  lastProgress: number;
  stalled: boolean;
  recovering?: number;
};

/** A single active timeline. Sample positions never enter the aggregates. */
export class PlaybackMeter {
  readonly media = { music: totals(), audiobook: totals(), radio: totals() };
  readonly radio = {
    tune_seconds: seconds(),
    retune_seconds: seconds(),
    stop_seconds: seconds(),
    unexpected_end: 0,
    manual_retry_result: outcomes()
  };
  readonly audiobook = {
    source_opens: 0,
    file_changes: 0,
    resume_error_seconds: seconds(),
    chapter_transition_seconds: seconds(),
    file_transition_seconds: seconds()
  };
  #bookRequested?: number;
  readonly music = { element_samples: 0, buffer_samples: 0, suspended_samples: 0 };
  readonly coverage = { samples: 0, gaps: 0, missing_seconds: 0 };
  #active?: Active;
  #last: number;

  constructor(private now = () => performance.now() / 1000) {
    this.#last = now();
  }

  // Fetching the latest book position may happen while the previous player is still active.
  requestBook() {
    this.#bookRequested = this.#time();
  }

  rejectBook(result: 'failed' | 'cancelled') {
    this.#time();
    this.#endBookRequest(result);
  }

  #endBookRequest(result: Result) {
    if (typeof this.#bookRequested !== 'number') return;
    this.#bookRequested = undefined;
    this.media.audiobook.start_attempts++;
    this.media.audiobook.start_result[result]++;
    if (result === 'failed') this.media.audiobook.fatal_errors++;
  }

  bookPlaying(position: number) {
    const now = this.#time();
    const active = this.#active;
    if (active?.medium !== 'audiobook' || active.pending !== 'resume') return;
    active.playingAt = now;
    active.position = position;
  }

  begin(medium: Medium, command: Command, read: Active['read'], position = 0) {
    const now = this.#time();
    const previous = this.#active?.medium;
    if (previous) this.stop(previous);
    const book = medium === 'audiobook';
    const requested = book && (command === 'play' || command === 'resume');
    // The request may predate this session or have timed out. Follow subsequent
    // progress without inventing a start at the moment the detail arrived.
    if (requested && this.#bookRequested === undefined) command = 'attach';
    if (command !== 'seek' && command !== 'attach') this.media[medium].start_attempts++;
    const commandAt = requested ? (this.#bookRequested ?? now) : now;
    if (requested) this.#bookRequested = undefined;
    if (book && command === 'advance') this.audiobook.file_changes++;
    this.#active = {
      medium,
      read,
      pending: command === 'attach' ? undefined : command,
      commandAt,
      target: book && command === 'resume' ? position : undefined,
      switched: !!previous && previous !== medium,
      position,
      progressed: false,
      lastProgress: now,
      stalled: false
    };
  }

  retry(medium: Medium, position: number) {
    const now = this.#time();
    const active = this.#active;
    if (!active || active.medium !== medium) return;
    active.position = position;
    this.#recover(active, now);
  }

  #recover(active: Active, since: number) {
    if (active.recovering !== undefined) return;
    active.recovering = since;
    this.media[active.medium].recovery_attempts++;
  }

  stop(medium: Medium, failed = false) {
    const now = this.#time();
    const active = this.#active;
    if (!active || active.medium !== medium) return;
    if (failed) this.media[medium].fatal_errors++;
    this.#finish(active, now, failed ? 'failed' : 'cancelled');
    this.#active = undefined;
  }

  radioStop() {
    const at = this.#time();
    this.stop('radio');
    return () => add(this.radio.stop_seconds, this.now() - at);
  }

  finish() {
    this.rejectBook('cancelled');
    if (this.#active) this.stop(this.#active.medium);
  }

  #finish(active: Active, now: number, result: Result) {
    const totals = this.media[active.medium];
    if (active.stalled) {
      totals.rebuffer_seconds += now - active.lastProgress;
      active.stalled = false;
    }
    if (active.recovering !== undefined) {
      totals.recovery_result[result]++;
      add(totals.recovery_seconds, now - active.recovering);
      active.recovering = undefined;
    }
    const command = active.pending;
    if (!command) return;
    active.pending = undefined;
    if (command !== 'seek') totals.start_result[result]++;
    if (command === 'manual-retry') this.radio.manual_retry_result[result]++;
    if (result !== 'success') return;
    const duration = now - active.commandAt;
    if (command === 'seek') return add(totals.seek_seconds, duration);
    add(totals.start_seconds, duration);
    if (active.medium === 'radio') {
      add(command === 'retune' ? this.radio.retune_seconds : this.radio.tune_seconds, duration);
    }
    if (command === 'resume') add(totals.resume_start_seconds, duration);
    if (command === 'advance') add(totals.transition_seconds, duration);
    if (command === 'advance' && active.medium === 'audiobook')
      add(this.audiobook.file_transition_seconds, duration);
    if (active.switched) add(totals.source_switch_seconds, duration);
  }

  // A suspended timer cannot distinguish playback from waiting. Break the measurement
  // at the last known sample and require fresh progress before counting another stall.
  #time() {
    const now = this.now();
    const elapsed = now - this.#last;
    const active = this.#active;
    if (elapsed > MAX_INTERVAL) {
      this.#endBookRequest('interrupted');
      this.coverage.gaps++;
      this.coverage.missing_seconds += elapsed;
      if (active) {
        this.#finish(active, this.#last, 'interrupted');
        active.progressed = false;
        active.chapter = undefined;
        active.position = active.read()?.position ?? active.position;
        active.lastProgress = now;
      }
    } else if (typeof this.#bookRequested === 'number' && now - this.#bookRequested >= TIMEOUT) {
      this.#endBookRequest('timeout');
    }
    this.#last = now;
    return now;
  }

  sample() {
    const now = this.#time();
    const active = this.#active;
    if (!active) return;
    this.coverage.samples++;
    if (active.pending && now - active.commandAt >= TIMEOUT) {
      this.#finish(active, now, 'timeout');
    }
    const totals = this.media[active.medium];
    const reading = active.read();
    if (reading?.mode === 'element') this.music.element_samples++;
    if (reading?.mode === 'buffer') this.music.buffer_samples++;
    if (reading?.suspended) this.music.suspended_samples++;
    const elapsed = now - active.lastProgress;
    if (reading && Number.isFinite(reading.position) && reading.position > active.position) {
      if (active.progressed && !active.stalled) totals.playing_seconds += elapsed;
      if (active.medium === 'audiobook') {
        if (
          active.chapter !== undefined &&
          reading.chapter !== undefined &&
          reading.chapter !== active.chapter
        ) {
          add(this.audiobook.chapter_transition_seconds, elapsed);
        }
        active.chapter = reading.chapter;
        if (
          active.pending === 'resume' &&
          active.playingAt !== undefined &&
          active.target !== undefined &&
          reading.rate
        ) {
          const played = (now - active.playingAt) * reading.rate;
          add(
            this.audiobook.resume_error_seconds,
            Math.abs(reading.position - active.target - played)
          );
        }
      }
      this.#finish(active, now, 'success');
      active.position = reading.position;
      active.progressed = true;
      active.lastProgress = now;
    } else if (active.progressed && !active.stalled && elapsed >= STALL) {
      totals.rebuffer_events++;
      active.stalled = true;
      this.#recover(active, active.lastProgress);
    }
  }
}

export function perHour(totals: PlaybackMeter['media'][Medium]) {
  const hours = totals.playing_seconds / 3600;
  return {
    rebuffer_events_per_hour: hours ? totals.rebuffer_events / hours : null,
    rebuffer_seconds_per_hour: hours ? totals.rebuffer_seconds / hours : null
  };
}
