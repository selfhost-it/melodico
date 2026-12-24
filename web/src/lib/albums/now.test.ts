import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { PlayerState } from '../player/engine.svelte';
import { FakeAudio } from '../player/fake-audio';
import { Player } from '../player/player.svelte';
import { nowOf, toggle } from './now';

const player = new Player({
  create: () => new FakeAudio() as unknown as HTMLAudioElement,
  storage: { getItem: () => null, setItem: () => {} }
});
const pause = vi.spyOn(player, 'pause');
const resume = vi.spyOn(player, 'resume');
const play = vi.hoisted(() => vi.fn());
vi.mock('../player/app', () => ({ appPlayer: () => player }));
vi.mock('../actions/actions', () => ({ play }));

const album = { kind: 'album' as const, id: 7, title: 'Ottava' };

beforeEach(() => {
  pause.mockClear();
  resume.mockClear();
  play.mockReset();
});

describe('nowOf', () => {
  it.each([
    ['playing', 'playing'],
    ['buffering', 'playing'],
    ['loading', 'playing'],
    ['paused', 'paused'],
    ['idle', undefined],
    ['error', undefined]
  ] satisfies [PlayerState, string | undefined][])('reads %s as %s', (state, now) => {
    player.engine.state = state;
    expect(player.playing).toBe(now === 'playing');
    expect(nowOf(7, 7)).toBe(now);
    expect(nowOf(8, 7)).toBe(undefined);
  });
});

describe('toggle', () => {
  it('plays an album whose queue has ended from its first track', () => {
    player.engine.state = 'idle';
    toggle(album, nowOf(7, 7));
    expect(play).toHaveBeenCalledWith(album);
    expect(player.resume).not.toHaveBeenCalled();
  });

  it('resumes a paused album and pauses a playing one', () => {
    toggle(album, 'paused');
    toggle(album, 'playing');
    expect(player.resume).toHaveBeenCalledOnce();
    expect(player.pause).toHaveBeenCalledOnce();
    expect(play).not.toHaveBeenCalled();
  });
});
