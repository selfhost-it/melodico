import { describe, expect, it } from 'vitest';
import { FakeAudio } from './fake-audio';
import { Player } from './player.svelte';
import type { Station } from '../radio/catalog';
import { Radio } from '../radio/listen.svelte';
import { run, shortcutOf } from './shortcuts';

/** A focused element: `control` when Space presses it. */
const element = (tagName: string, { type = '', control = false, editable = false } = {}) => ({
  tagName,
  type,
  isContentEditable: editable,
  matches: () => control
});
const press = (key: string, target: unknown = element('BODY'), extra = {}) =>
  shortcutOf({
    key,
    target: target as EventTarget,
    shiftKey: false,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    defaultPrevented: false,
    ...extra
  });

describe('shortcutOf', () => {
  it('maps the keys of the player', () => {
    expect(press('t')).toBe('lyrics');
    expect(press('T')).toBe('lyrics');
    expect(press('t', element('TEXTAREA'))).toBeUndefined();
    expect(press(' ')).toBe('toggle');
    expect(press('ArrowLeft')).toBe('back');
    expect(press('ArrowRight')).toBe('forward');
    expect(press('ArrowLeft', undefined, { shiftKey: true })).toBe('previous');
    expect(press('ArrowRight', undefined, { shiftKey: true })).toBe('next');
    expect(press('ArrowUp')).toBe('louder');
    expect(press('ArrowDown')).toBe('quieter');
    expect(press('m')).toBe('mute');
    expect(press('M', undefined, { shiftKey: true })).toBe('mute');
    expect(press('?', undefined, { shiftKey: true })).toBe('help');
    expect(press('a')).toBeUndefined();
    expect(press(' ', null)).toBe('toggle');
  });

  it('stays off in text fields, with modifiers and when a control used the key', () => {
    expect(press('m', element('INPUT', { type: 'search' }))).toBeUndefined();
    expect(press(' ', element('TEXTAREA'))).toBeUndefined();
    expect(press('ArrowLeft', element('DIV', { editable: true }))).toBeUndefined();
    expect(press('ArrowLeft', element('SELECT'))).toBeUndefined();
    expect(press('m', element('INPUT', { type: 'checkbox', control: true }))).toBe('mute');
    expect(press(' ', element('BUTTON', { control: true }))).toBeUndefined();
    expect(press('ArrowRight', element('BUTTON', { control: true }))).toBe('forward');
    expect(press('ArrowRight', undefined, { defaultPrevented: true })).toBeUndefined();
    expect(press('m', undefined, { ctrlKey: true })).toBeUndefined();
    expect(press('ArrowLeft', undefined, { metaKey: true })).toBeUndefined();
    expect(press('ArrowLeft', undefined, { altKey: true })).toBeUndefined();
  });
});

describe('run', () => {
  const player = () => {
    const p = new Player({
      create: () => new FakeAudio() as unknown as HTMLAudioElement,
      fetch: async () => new Response(null, { headers: { 'X-Melodico-Stream': 'original' } }),
      storage: { getItem: () => null, setItem: () => {} }
    });
    p.play([1, 2, 3].map((id) => ({ id, duration_ms: 60_000, title: `T${id}` })));
    return p;
  };

  it('does nothing without a track, nor for help', () => {
    const p = new Player({ create: () => new FakeAudio() as unknown as HTMLAudioElement });
    expect(run('toggle', p)).toBe(false);
    expect(run('help', player())).toBe(false);
  });

  it('moves, skips and changes the volume', () => {
    const p = player();
    p.engine.setVolume(0.95);
    expect(run('louder', p)).toBe(true);
    expect(p.engine.volume).toBe(1);
    run('quieter', p);
    run('quieter', p);
    expect(p.engine.volume).toBe(0.8);
    run('mute', p);
    expect(p.engine.muted).toBe(true);
    run('mute', p);
    expect(p.engine.muted).toBe(false);
    for (const key of ['louder', 'quieter'] as const) {
      run('mute', p);
      run(key, p);
      expect(p.engine.muted).toBe(false);
    }
    run('forward', p);
    expect(p.engine.position).toBe(5);
    run('back', p);
    run('back', p);
    expect(p.engine.position).toBe(0);
    run('next', p);
    expect(p.queue.current?.id).toBe(2);
    run('previous', p);
    expect(p.queue.current?.id).toBe(1);
  });

  it('pauses and plays', () => {
    const p = player();
    expect(p.playing).toBe(true);
    run('toggle', p);
    expect(p.playing).toBe(false);
  });

  it('drives the station on air: no seek, the volume of the player', () => {
    const p = new Player({ create: () => new FakeAudio() as unknown as HTMLAudioElement });
    const radio = new Radio(() => new FakeAudio() as unknown as HTMLAudioElement);
    expect(run('toggle', p, radio)).toBe(false);
    radio.play({ id: 'a', name: 'Radio A' } as Station);
    expect(run('forward', p, radio)).toBe(false);
    expect(run('quieter', p, radio)).toBe(true);
    expect(p.engine.volume).toBe(0.9);
    expect(run('toggle', p, radio)).toBe(true);
    expect(radio.on).toBe(false);
    expect(run('toggle', p, radio)).toBe(true);
    expect(radio.playing('a')).toBe(true);
  });
});
