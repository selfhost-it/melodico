import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { PlayerState } from '../player/engine.svelte';
import { nowOf, toggle } from './now';

const { player, play } = vi.hoisted(() => ({
  player: { engine: { state: 'idle' as string }, pause: vi.fn(), resume: vi.fn() },
  play: vi.fn()
}));
vi.mock('../player/app', () => ({ appPlayer: () => player }));
vi.mock('../actions/actions', () => ({ play }));

const album = { kind: 'album' as const, id: 7, title: 'Ottava' };

beforeEach(() => {
  player.pause.mockReset();
  player.resume.mockReset();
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
  ] as [PlayerState, string | undefined][])('reads %s as %s', (state, now) => {
    player.engine.state = state;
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
