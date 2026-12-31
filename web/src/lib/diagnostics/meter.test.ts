import { expect, it } from 'vitest';
import { PlaybackMeter, perHour } from './meter';

function clock() {
  let now = 0;
  const meter = new PlaybackMeter(() => now);
  const reading = { position: 0 };
  const play = () => meter.begin('music', 'play', () => reading);
  const step = (duration: number, progress = 0) => {
    now += duration;
    reading.position += progress;
    meter.sample();
  };
  return { meter, play, step, totals: meter.media.music, reading };
}

it('counts one interruption until movement, without relying on event names', () => {
  const { meter, play, step, totals } = clock();
  play();
  step(1);
  step(0.25, 0.1);
  step(1, 1);
  step(0.5);
  step(0.5);
  step(1);
  meter.retry('music', 1.1);
  step(0.25, 0.2);
  step(1, 1);
  expect(totals).toMatchObject({
    start_attempts: 1,
    start_seconds: { count: 1, sum: 1.25 },
    playing_seconds: 2,
    rebuffer_events: 1,
    rebuffer_seconds: 2.25,
    recovery_attempts: 1,
    recovery_result: { success: 1 },
    recovery_seconds: { count: 1, sum: 2.25 }
  });
  expect(perHour(totals).rebuffer_events_per_hour).toBe(1800);
});

it('excludes pause, seek, replacement and gaps in coverage', () => {
  const { meter, play, step, totals, reading } = clock();
  play();
  step(0.25, 0.2);
  meter.stop('music');
  step(1);
  meter.begin('music', 'resume', () => reading, reading.position);
  step(0.5, 0.3);
  meter.begin('music', 'seek', () => reading, 4);
  step(1, 3.5);
  step(0.25, 0.2);
  step(100);
  step(1, 1);
  meter.begin('radio', 'play', () => reading);
  step(1);
  expect(meter.coverage).toMatchObject({ gaps: 1, missing_seconds: 100 });
  expect(totals).toMatchObject({
    start_attempts: 2,
    resume_start_seconds: { count: 1, sum: 0.5 },
    seek_seconds: { count: 1, sum: 1.25 },
    rebuffer_events: 0,
    playing_seconds: 0
  });
  expect(perHour(totals).rebuffer_seconds_per_hour).toBeNull();
  expect(meter.media.radio.source_switch_seconds.sum).toBe(1);
});

it('accounts once for each unsuccessful start and closes a stalled recovery', () => {
  const { meter, play, step, totals } = clock();
  play();
  play();
  meter.retry('music', 0);
  meter.stop('music', true);
  play();
  for (let i = 0; i < 30; i++) step(1);
  play();
  step(10);
  play();
  step(0.5, 1);
  step(1);
  meter.finish();
  expect(totals.start_attempts).toBe(5);
  expect(totals.start_result).toEqual({
    success: 1,
    cancelled: 1,
    timeout: 1,
    failed: 1,
    interrupted: 1
  });
  expect(totals.recovery_result).toMatchObject({ failed: 1, cancelled: 1 });
  expect(totals.fatal_errors).toBe(1);
  expect(totals.rebuffer_seconds).toBe(1);
});
