import { connectMediaSession } from '../player/media-session.svelte';
import { run } from '../player/shortcuts';
import { afterEach, expect, it, vi } from 'vitest';
import { FakeAudio } from '../player/fake-audio';
import { Player } from '../player/player.svelte';
import { BookPreferences } from './book-prefs';
import { setup } from './fake-book-player';
import { connectBook } from './player.svelte';

afterEach(() => {
  vi.unstubAllGlobals();
});

it.each([
  [true, 12.345, 4],
  [false, 2.345, 5]
] as const)('resumes with file-relative time (single file %s)', async (single, time, id) => {
  const { player, detail, media } = setup(single);
  player.play(detail);
  await Promise.resolve();
  expect(media.src).toContain('/api/audiobooks/3/files/' + id + '/stream?quality=auto');
  expect(media.currentTime).toBeCloseTo(time);
  expect(player.chapter?.idx).toBe(1);
  await player.stop();
});

it('resumes progress from another device at the account speed without a local choice', async () => {
  const { player, detail, media } = setup();
  vi.stubGlobal('localStorage', { getItem: () => null, setItem: vi.fn() });
  player.preferences = new BookPreferences(1, () => ({
    book_speed: 1.5,
    book_skip_back: 15,
    book_skip_forward: 30
  }));
  player.play(detail);
  await Promise.resolve();
  expect(player.position).toBe(detail.book.progress!.position_ms);
  expect(media).toMatchObject({ playbackRate: 1.5 });
  await player.stop();
});

it('replays an automatically finished book from zero but honors an explicit position', async () => {
  const { player, detail, media } = setup();
  detail.book.status = 'finished';
  detail.book.progress!.finished = true;
  player.play(detail);
  expect(player.position).toBe(0);
  expect(player.chapter?.idx).toBe(0);
  expect(media.currentTime).toBe(0);
  player.play(detail, 11_000);
  expect(player.position).toBe(11_000);
  await player.stop();
});

it('changes file at the boundary, uses offset on transcodes and finishes', async () => {
  const { player, detail, media, saves } = setup(false, 'mp3');
  player.play(detail, 0);
  media.emit('playing');
  media.emit('ended');
  expect(media.src).toContain('/files/5/');
  expect(player.position).toBe(10000);
  player.seek(12000);
  await Promise.resolve();
  expect(media.src).toContain('offset=2.000');
  media.emit('playing');
  media.at(1);
  expect(player.position).toBe(13000);
  media.emit('ended');
  expect(player.playing).toBe(false);
  await player.stop();
  expect(saves().at(-1)?.[0]).toBe(20000);
});

it('pauses music without moving its queue, index or playback position', async () => {
  vi.stubGlobal('document', new EventTarget());
  vi.stubGlobal('addEventListener', vi.fn());
  vi.stubGlobal('removeEventListener', vi.fn());
  const audios: FakeAudio[] = [];
  const music = new Player({
    create: () => {
      const audio = new FakeAudio();
      audios.push(audio);
      return audio as unknown as HTMLAudioElement;
    }
  });
  music.play(
    [1, 2].map((id) => ({ id, title: String(id), duration_ms: 60000 })),
    1
  );
  audios[0].emit('playing');
  audios[0].at(16);
  const { player, detail } = setup();
  const disconnect = connectBook(music, { stop: vi.fn(), expanded: false }, player);
  try {
    player.play(detail, 0);
    expect(music.engine.state).toBe('paused');
    await player.stop();
    expect(music.queue.tracks.map((t) => t.id)).toEqual([1, 2]);
    expect(music.queue.index).toBe(1);
    expect(music.engine.position).toBe(16);
    // With the music still, too, a "Casuale" waiting for its tracks gives way to the book.
    const { turns } = music;
    player.play(detail, 0);
    expect(music.turns).toBe(turns + 1);
  } finally {
    disconnect();
  }
});

it('preserves pitch and speed on a seek, new file and resume, resetting on revocation', async () => {
  const { player, detail, media, save } = setup(false);
  player.play(detail, 0);
  player.setSpeed(2);
  player.setSpeed(2.5);
  player.seek(5000);
  await Promise.resolve();
  expect(media).toMatchObject({
    playbackRate: 2,
    defaultPlaybackRate: 2,
    preservesPitch: true
  });
  media.emit('ended');
  expect(media.src).toContain('/files/5/');
  expect(media).toMatchObject({ playbackRate: 2 });
  player.pause();
  await Promise.resolve();
  player.setSpeed(0.8);
  player.setSpeed(0.75);
  await player.resume();
  await Promise.resolve();
  expect(media).toMatchObject({ playbackRate: 0.8, preservesPitch: true });
  media.emit('playing');
  media.at(4);
  player.setAllowed(false);
  player.play(detail);
  expect(player.detail).toBeNull();
  expect(player.speed).toBe(1);
  expect(media.paused).toBe(true);
  await player.stop();
  expect(save).toHaveBeenCalledTimes(1);
});

it.each([true, false])(
  'moves by book time across chapters and clamps skips (single %s)',
  async (single) => {
    const { player, detail, media, saves } = setup(single);
    detail.book.duration_ms = 70000;
    detail.chapters[1].end_ms = 70000;
    player.play(detail, 0);
    player.move('forward');
    await Promise.resolve();
    expect(media.currentTime).toBe(single ? 30 : 20);
    player.pause();
    player.move('back');
    expect(player.position).toBe(15000);
    player.move('previous');
    expect(player.position).toBe(0);
    player.move('next');
    player.move('next');
    expect(player.position).toBe(10000);
    player.move('back');
    expect(player.position).toBe(0);
    expect(player.playing).toBe(false);
    await player.resume();
    player.seek(60000);
    player.move('forward');
    expect(player.playing).toBe(false);
    await player.stop();
    expect(saves().at(-1)).toEqual([70000, false, false]);
  }
);

it('hands the media keys and keyboard back to the same queue after the book closes', async () => {
  const { player, detail, remote } = setup();
  const music = new Player({ create: () => new FakeAudio() as unknown as HTMLAudioElement });
  music.restore([{ id: 7, title: 'Track', duration_ms: 60000 }], 0, 17);
  const handlers = new Map<string, MediaSessionActionHandler>();
  const session = {
    setActionHandler(action: string, handler: MediaSessionActionHandler) {
      handlers.set(action, handler);
    }
  };
  const disconnect = connectMediaSession(
    music,
    session as unknown as MediaSession,
    class {} as unknown as typeof MediaMetadata,
    undefined,
    player
  );
  const action = (action: MediaSessionAction, seekTime?: number) =>
    handlers.get(action)!({ action, seekTime });
  player.play(detail, 0);
  action('pause');
  run('next', music, undefined, player);
  action('seekto', 2);
  expect(player.position).toBe(12000);
  action('previoustrack');
  expect(player.position).toBe(0);
  action('nexttrack');
  action('seekforward');
  expect(player.position).toBe(20000);
  action('seekbackward');
  expect(player.position).toBe(5000);
  await action('play');
  expect(player.playing).toBe(true);
  expect(player.position).toBe(5000);
  action('pause');
  await player.settled();
  remote.position_ms = 14000;
  await action('play');
  expect(player.position).toBe(14000);
  action('pause');
  await player.settled();
  remote.position_ms = 17000;
  run('toggle', music, undefined, player);
  await vi.waitFor(() => expect(player.position).toBe(17000));
  await player.stop();
  expect(music.engine.position).toBe(17);
  action('seekforward');
  expect(music.engine.position).toBe(27);
  disconnect();
});

it('keeps a skip to the end paused, and a return to it, but permits replay', async () => {
  const { player, media, detail, remote, saves } = setup();
  player.play(detail);
  player.move('forward');
  await player.settled();
  expect(player.position).toBe(detail.book.duration_ms);
  expect(player.playing).toBe(false);
  expect(media.plays).toBe(0);
  expect(saves()).toEqual([[20000, false, false]]);
  const finished = { ...detail, book: { ...detail.book, progress: { ...remote } } };
  await player.resume();
  expect(player.position).toBe(0);
  expect(media.plays).toBe(1);
  player.play(finished, detail.book.duration_ms);
  expect(player.position).toBe(20000);
  expect(player.playing).toBe(false);
  await player.stop();
});
