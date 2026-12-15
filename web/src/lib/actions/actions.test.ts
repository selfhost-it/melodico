import { afterEach, describe, expect, it, vi } from 'vitest';

const player = vi.hoisted(() => ({ setShuffle: vi.fn(), play: vi.fn() }));
const source = vi.hoisted(() => ({ tracks: [] as { id: number; disabled: boolean }[] }));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => path }));
vi.mock('../player/app', () => ({ appPlayer: () => player }));
vi.mock('../player/sources', () => ({ tracksOf: async () => source.tracks }));
vi.mock('./userdata.svelte', () => ({ setDisabled: vi.fn(), shown: vi.fn() }));

import { shuffle } from './actions';

const eco = { kind: 'artist', id: 7, name: 'Eco' } as const;

describe('shuffle', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.clearAllMocks();
  });

  it('turns shuffle on and starts from a playable track at random', async () => {
    source.tracks = [
      { id: 1, disabled: false },
      { id: 2, disabled: true },
      { id: 3, disabled: false }
    ];
    vi.spyOn(Math, 'random').mockReturnValue(0.9);
    await shuffle(eco);
    expect(player.setShuffle).toHaveBeenCalledWith(true);
    expect(player.play).toHaveBeenCalledWith(source.tracks, 2);
  });

  it('leaves the player alone without a playable track', async () => {
    source.tracks = [{ id: 1, disabled: true }];
    await shuffle(eco);
    expect(player.setShuffle).not.toHaveBeenCalled();
    expect(player.play).not.toHaveBeenCalled();
  });
});
