import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { diagnosing } from './active';
import { diagnostics, LIMIT_MS } from './session.svelte';

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  diagnostics.discard();
  vi.useRealTimers();
});

it('is off by default, retains a stopped session only until discard and releases both timers', () => {
  expect(diagnosing()).toBeUndefined();
  diagnostics.start();
  let time = 0;
  diagnosing()?.begin('radio', 'play', () => ({ position: ++time }));
  vi.advanceTimersByTime(1000);
  diagnostics.stop();
  expect(diagnosing()).toBeUndefined();
  expect(vi.getTimerCount()).toBe(0);
  expect(diagnostics.result?.radio.playing_seconds).toBe(0.75);
  diagnostics.discard();
  expect(diagnostics.result).toBeUndefined();
  diagnostics.start();
  expect(diagnosing()?.media.radio.start_attempts).toBe(0);
  diagnostics.discard();
  expect(diagnosing()).toBeUndefined();
});

it('expires before accepting the next command in a suspended tab', () => {
  diagnostics.start();
  vi.setSystemTime(Date.now() + LIMIT_MS + 100);
  diagnosing()?.begin('music', 'play', () => ({ position: 1 }));
  expect(diagnostics.running).toBe(false);
  expect(diagnostics.result?.music.start_attempts).toBe(0);
  expect(diagnostics.result?.duration_seconds).toBe(1800);
});

it('expires on monotonic time even if the wall clock is moved back', () => {
  diagnostics.start();
  vi.setSystemTime(Date.now() - LIMIT_MS);
  vi.advanceTimersByTime(LIMIT_MS);
  expect(diagnostics.running).toBe(false);
  expect(vi.getTimerCount()).toBe(0);
});
