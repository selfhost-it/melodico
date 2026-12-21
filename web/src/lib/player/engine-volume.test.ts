import { describe, expect, it } from 'vitest';
import { VOLUME_KEY } from './engine.svelte';
import { fixture } from './engine-fixture';

describe('the volume', () => {
  it('is kept in the browser and applies to both elements', () => {
    const { engine, audios, stored } = fixture();
    const player = engine();
    expect(player.volume).toBe(1);
    player.setVolume(0.4);
    expect(audios.map((a) => a.volume)).toEqual([0.4, 0.4]);
    expect(stored.get(VOLUME_KEY)).toBe('0.4');
    player.setVolume(3);
    expect(player.volume).toBe(1);
    stored.set(VOLUME_KEY, '0.25');
    expect(engine().volume).toBe(0.25);
    stored.set(VOLUME_KEY, 'loud');
    expect(engine().volume).toBe(1);
  });

  it('mutes both elements and keeps the volume for when it ends', () => {
    const { engine, audios } = fixture();
    const player = engine();
    player.setVolume(0.6);
    player.setMuted(true);
    expect(audios.map((a) => a.volume)).toEqual([0, 0]);
    expect(player.volume).toBe(0.6);
    player.setMuted(false);
    expect(audios.map((a) => a.volume)).toEqual([0.6, 0.6]);
    // A new volume turns the sound on again.
    player.setMuted(true);
    player.setVolume(0.7);
    expect(player.muted).toBe(false);
    expect(audios.map((a) => a.volume)).toEqual([0.7, 0.7]);
  });
});
