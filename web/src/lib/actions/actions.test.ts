import { beforeEach, describe, expect, it, vi } from 'vitest';

const source = vi.hoisted(() => ({ tracks: vi.fn(), radio: vi.fn() }));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => path }));
vi.mock('../player/app', () => ({ appPlayer: () => player }));
vi.mock('../player/sources', () => ({ tracksOf: source.tracks, artistRadio: source.radio }));
vi.mock('./userdata.svelte', () => ({ setDisabled: vi.fn(), shown: vi.fn() }));

import { ApiError } from '../api';
import { toasts } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { FakeAudio } from '../player/fake-audio';
import { Player } from '../player/player.svelte';
import type { QueueTrack } from '../player/queue.svelte';
import { can, menu, play, playRadio, shuffle, shuffleTracks } from './actions';

const eco = { kind: 'artist', id: 7, name: 'Eco' } as const;
let player: Player;

const track = (id: number): QueueTrack => ({ id, duration_ms: 1000, title: `T${id}` });
const queue = () => player.queue.tracks.map((t) => t.id);
const make = () =>
  new Player({
    create: () => new FakeAudio() as unknown as HTMLAudioElement,
    fetch: async () => new Response(null, { headers: { 'X-Melodico-Stream': 'original' } }),
    storage: { getItem: () => null, setItem: () => {} },
    random: () => 0
  });

beforeEach(() => {
  player = make();
  toasts.splice(0);
});

describe('can', () => {
  const editor = { role: 'admin', libraries: ['music'], permissions: [] } as unknown as Parameters<
    typeof can
  >[0];

  it('searches metadata only with Deezer on and an admin with Music access', () => {
    expect(can(editor, { deezer: true }).metadata).toBe(true);
    expect(can(editor, { deezer: false }).metadata).toBe(false);
    expect(can(editor).metadata).toBe(false);
    const other = {
      role: 'user',
      libraries: ['music'],
      permissions: ['edit_metadata']
    } as unknown as Parameters<typeof can>[0];
    expect(can(other, { deezer: true }).metadata).toBe(false);
  });
});

describe.each([
  ['"Riproduci"', () => play(eco), source.tracks],
  ['"Radio dell’artista"', () => playRadio(eco.id), source.radio]
])('%s', (_, press, answer) => {
  it('says when the server does not give the tracks, and the music goes on', async () => {
    player.play([track(1)]);
    answer.mockRejectedValueOnce(new TypeError('offline'));
    await press();
    // The API client has already said why it refused.
    answer.mockRejectedValueOnce(new ApiError(403, 'forbidden_library', 'no music library'));
    await press();
    expect([player.playing, queue()]).toEqual([true, [1]]);
    expect(toasts.map((t) => t.message)).toEqual([m.error_generic()]);
  });

  it('pressed twice, plays the tracks of the second press', async () => {
    const answers = [1, 2].map(() => Promise.withResolvers<QueueTrack[]>());
    for (const { promise } of answers) answer.mockReturnValueOnce(promise);
    const presses = [press(), press()];
    // The first answer is the last to come.
    answers[1].resolve([track(2)]);
    await presses[1];
    answers[0].resolve([track(1)]);
    await presses[0];
    expect(queue()).toEqual([2]);
  });
});

it('says when the radio of an artist has no tracks, and the music goes on', async () => {
  player.play([track(1)]);
  source.radio.mockResolvedValue([]);
  await playRadio(eco.id);
  expect(queue()).toEqual([1]);
  expect(toasts.map((t) => t.message)).toEqual([m.artist_radio_empty()]);
});

it.each([m.action_play_next(), m.action_add_to_queue()])(
  '"%s" says when the server does not give the tracks',
  async (label) => {
    const item = menu(eco, undefined).items.find((i) => 'label' in i && i.label === label);
    const select = () => (item as { onSelect: () => void }).onSelect();
    source.tracks.mockRejectedValueOnce(new TypeError('offline'));
    select();
    await vi.waitFor(() => expect(toasts.map((t) => t.message)).toEqual([m.error_generic()]));
    source.tracks.mockResolvedValueOnce([track(3)]);
    select();
    await vi.waitFor(() => expect(queue()).toEqual([3]));
  }
);

describe('shuffle', () => {
  it('plays the tracks of the target shuffled', async () => {
    source.tracks.mockResolvedValue([track(1), track(2), track(3)]);
    await shuffle(eco);
    // The draw 0 starts from the first track and puts the others, [2, 3], as [3, 2].
    expect([player.queue.shuffle, queue()]).toEqual([true, [1, 3, 2]]);
  });

  it('says when the server does not give the tracks, and leaves the player alone', async () => {
    expect(await shuffleTracks(Promise.reject(new TypeError('offline')))).toBe(false);
    // The API client has already said why it refused.
    const refused = new ApiError(403, 'forbidden_library', 'no music library');
    expect(await shuffleTracks(Promise.reject(refused))).toBe(false);
    expect(queue()).toEqual([]);
    expect(toasts.map((t) => t.message)).toEqual([m.error_generic()]);
  });

  it.each<[string, () => void, number[]]>([
    ['a track the user plays', () => player.play([track(1)]), [1]],
    ['a pause, as of a station that starts', () => player.pause(), []],
    ['a sign-out', () => (player = make()), []]
  ])('gives way to %s while the server draws', async (_, act, left) => {
    const draw = Promise.withResolvers<QueueTrack[]>();
    const late = shuffleTracks(draw.promise);
    act();
    draw.resolve([track(8), track(9)]);
    expect(await late).toBe(false);
    expect(queue()).toEqual(left);
  });

  it('pressed twice, plays the second draw alone', async () => {
    const draws = [1, 2].map(() => Promise.withResolvers<QueueTrack[]>());
    const played = draws.map((draw) => shuffleTracks(draw.promise));
    draws.forEach((draw, i) => draw.resolve([track(i)]));
    expect(await Promise.all(played)).toEqual([false, true]);
    expect(queue()).toEqual([1]);
  });

  it('plays even if the saved queue comes back while the server draws', async () => {
    const draw = Promise.withResolvers<QueueTrack[]>();
    const played = shuffleTracks(draw.promise);
    player.restore([track(1)], 0, 0);
    draw.resolve([track(2)]);
    expect(await played).toBe(true);
    expect(queue()).toEqual([2]);
  });
});
