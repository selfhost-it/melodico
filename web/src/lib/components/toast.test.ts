import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, dismiss, toast, toasts } from './toast.svelte';

describe('toast', () => {
  afterEach(() => {
    vi.useRealTimers();
    toasts.splice(0);
  });

  it('adds a message and removes it after the timeout', () => {
    vi.useFakeTimers();
    const id = toast('Aggiunto alla coda', 1000);
    expect(toasts).toEqual([{ id, message: 'Aggiunto alla coda' }]);
    vi.advanceTimersByTime(999);
    expect(toasts).toHaveLength(1);
    vi.advanceTimersByTime(1);
    expect(toasts).toEqual([]);
  });

  it('carries the button of the toast', () => {
    const run = () => {};
    const id = toast('Nuova versione disponibile', 0, { label: 'Aggiorna', run });
    expect(toasts).toEqual([
      { id, message: 'Nuova versione disponibile', action: { label: 'Aggiorna', run } }
    ]);
  });

  it('runs the button once and goes', () => {
    const run = vi.fn();
    toast('«Blu» tolto dalla playlist', 6000, { label: 'Annulla', run });
    act(toasts[0]);
    expect(run).toHaveBeenCalledOnce();
    expect(toasts).toEqual([]);
  });

  it('keeps a message without timeout until it is dismissed', () => {
    vi.useFakeTimers();
    const a = toast('a', 0);
    const b = toast('b', 0);
    expect(b).toBeGreaterThan(a);
    vi.advanceTimersByTime(60_000);
    dismiss(a);
    expect(toasts.map((t) => t.message)).toEqual(['b']);
    dismiss(a);
    expect(toasts).toHaveLength(1);
  });
});
