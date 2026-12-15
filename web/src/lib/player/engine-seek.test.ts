import { expect, it } from 'vitest';
import { AudioEngine, type Track } from './engine.svelte';
import { FakeAudio } from './fake-audio';

// A seek that waits for the answer to HEAD: Chromium can fire the timeupdate of a pause
// after the arrow keys that follow it.
const track: Track = { id: 7, duration_ms: 60_000 };

it('keeps the position of a seek that waits for the server, against a late timeupdate', async () => {
  const audios: FakeAudio[] = [];
  let answer = () => {};
  const player = new AudioEngine({
    create: () => audios[audios.push(new FakeAudio()) - 1] as unknown as HTMLAudioElement,
    storage: { getItem: () => null, setItem: () => {} },
    fetch: () =>
      new Promise<Response>((resolve) => {
        answer = () =>
          resolve(new Response(null, { headers: { 'X-Melodico-Stream': 'original' } }));
      })
  });
  player.play(track);
  const audio = audios[0];
  audio.emit('playing');
  audio.at(2);
  player.pause();
  player.seek(player.position + 5);
  // The timeupdate of the pause, after the first key.
  audio.at(2);
  expect(player.position).toBe(7);
  player.seek(player.position + 5);
  answer();
  await new Promise((resolve) => setTimeout(resolve));
  expect(audio.currentTime).toBe(12);
  audio.emit('timeupdate');
  expect(player.position).toBe(12);
});

it('drops a seek still waiting for HEAD when the next track plays', () => {
  const audios: FakeAudio[] = [];
  const player = new AudioEngine({
    create: () => audios[audios.push(new FakeAudio()) - 1] as unknown as HTMLAudioElement,
    storage: { getItem: () => null, setItem: () => {} },
    // A HEAD that never answers.
    fetch: () => new Promise<Response>(() => {})
  });
  player.play(track);
  player.seek(10);
  player.next = { id: 8, duration_ms: 60_000 };
  player.skip();
  const audio = audios.find((a) => a.src.includes('/8/'))!;
  audio.at(3);
  expect(player.track?.id).toBe(8);
  expect(player.position).toBe(3);
});
