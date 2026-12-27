import { beforeEach, describe, expect, it, vi } from 'vitest';
import { FakeAudio } from '../player/fake-audio';
import { Player } from '../player/player.svelte';
import { playButton, playFrom, playOnClick } from './row';

const player = new Player({
  create: () => new FakeAudio() as unknown as HTMLAudioElement,
  storage: { getItem: () => null, setItem: () => {} }
});
const pause = vi.spyOn(player, 'pause').mockImplementation(() => {});
const resume = vi.spyOn(player, 'resume').mockImplementation(() => {});
const page = vi.hoisted(() => ({ menu: false, disabled: undefined as boolean | undefined }));
vi.mock('../player/app', () => ({ appPlayer: () => player }));
vi.mock('./actions', () => ({ play: vi.fn() }));
vi.mock('./userdata.svelte', () => ({
  shown: (_kind: string, _id: number, _field: string, server: boolean) => page.disabled ?? server
}));
vi.stubGlobal('document', { querySelector: () => (page.menu ? {} : null) });

const track = (id: number, disabled = false) => ({
  id,
  title: `Brano ${id}`,
  duration_ms: 1000,
  disabled
});
const start = vi.fn();

/**
 * A click on the row of `of`, on the part that matches `part`, such as "a", or on the row itself. With
 * a menu open, the press closes it.
 */
function click(of: ReturnType<typeof track> | null, { part = '', detail = 1 } = {}) {
  const row = playOnClick(of, start);
  if (detail) row.onpointerdown();
  page.menu = false;
  const closest = (selector: string) => (selector.split(', ').includes(part) ? {} : null);
  row.onclick({ target: { closest }, detail } as unknown as MouseEvent);
}

beforeEach(() => {
  for (const mock of [pause, resume, start]) mock.mockClear();
  Object.assign(page, { menu: false, disabled: undefined });
  player.queue.playNow([track(1), track(2)]);
});

describe('playOnClick', () => {
  it('starts another track', () => {
    click(track(2));
    expect(start).toHaveBeenCalledOnce();
    expect(pause).not.toHaveBeenCalled();
  });

  it('pauses the track that plays or loads, and resumes it', () => {
    for (const state of ['playing', 'loading', 'buffering'] as const) {
      player.engine.state = state;
      click(track(1));
    }
    expect(pause).toHaveBeenCalledTimes(3);
    player.engine.state = 'paused';
    click(track(1));
    expect(resume).toHaveBeenCalledOnce();
    expect(start).not.toHaveBeenCalled();
  });

  it('starts the track of the player again once it ended or failed', () => {
    for (const state of ['idle', 'error'] as const) {
      player.engine.state = state;
      click(track(1));
    }
    expect(start).toHaveBeenCalledTimes(2);
  });

  it('leaves out the second click of a double click', () => {
    click(track(2), { detail: 2 });
    expect(start).not.toHaveBeenCalled();
  });

  it.each(['a', 'button:not(.play)', '.stars', '.rating', '.actions'])(
    'leaves %s alone',
    (part) => {
      click(track(2), { part });
      expect(start).not.toHaveBeenCalled();
    }
  );

  it('leaves out the click that closes a menu, not the next one or the keyboard', () => {
    page.menu = true;
    click(track(2));
    expect(start).not.toHaveBeenCalled();
    click(track(2), { detail: 0 });
    click(track(2));
    expect(start).toHaveBeenCalledTimes(2);
  });

  it('leaves out the end of the press that opened a menu', () => {
    const row = playOnClick(track(2), start);
    row.onpointerdown();
    page.menu = true;
    row.onclick({ target: { closest: () => null }, detail: 1 } as unknown as MouseEvent);
    expect(start).not.toHaveBeenCalled();
  });

  it('does nothing on a track that is disabled, also just now, or gone from the library', () => {
    click(track(2, true));
    click(null);
    page.disabled = true;
    click(track(2));
    expect(start).not.toHaveBeenCalled();
    page.disabled = false;
    click(track(2, true));
    expect(start).toHaveBeenCalledOnce();
  });
});

describe('playFrom', () => {
  it('plays the list as its rows show it, with the changes the server has not confirmed', () => {
    const list = [track(1), track(2, true), track(3)];
    expect(playFrom(list, 1)).toBe(true);
    expect(player.queue.current?.id).toBe(3);
    page.disabled = false;
    expect(playFrom(list, 1)).toBe(true);
    expect(player.queue.current?.id).toBe(2);
    page.disabled = true;
    expect(playFrom(list, 1)).toBe(false);
  });
});

describe('playButton', () => {
  it('says what a click does', () => {
    player.engine.state = 'playing';
    expect(playButton(track(1))).toMatchObject({ icon: 'pause', label: 'Metti in pausa Brano 1' });
    expect(playButton(track(2))).toMatchObject({ icon: 'play', label: 'Riproduci Brano 2' });
    player.engine.state = 'paused';
    expect(playButton(track(1))).toMatchObject({ icon: 'play', label: 'Riproduci Brano 1' });
    expect(playButton(track(2, true))).toEqual({
      off: true,
      icon: 'play',
      label: 'Brano 2: brano disattivato'
    });
  });
});
