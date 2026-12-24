export const TOTAL = 100_000;
export const PAGE = 500;
const formats = [
  [35, 'flac', 16, 44100, 900, true],
  [20, 'mp3', null, 44100, 320, false],
  [15, 'mp3', null, 44100, 245, false],
  [10, 'aac', null, 44100, 256, false],
  [6, 'flac', 24, 96000, 2950, true],
  [4, 'alac', 16, 44100, 850, true],
  [3, 'opus', null, 48000, 160, false],
  [3, 'vorbis', null, 44100, 192, false],
  [4, 'wav', 16, 44100, 1411, true]
] as const;

export function track(i: number) {
  const album = Math.floor(i / 12.5);
  const artist = album % 874;
  let f = (album * 37) % 100;
  const [, codec, bit_depth, sample_rate, bitrate, lossless] = formats.find(
    ([share]) => (f -= share) < 0
  )!;
  return {
    id: i + 1,
    title: `Brano ${i + 1}`,
    artists: [{ id: artist + 1, name: `Artista ${artist + 1}` }],
    guests: i % 9 === 0 ? [{ id: 900, name: 'Ospite' }] : [],
    album: `Album ${album + 1}`,
    album_id: album + 1,
    genres: [{ id: (album % 20) + 1, name: `Genere ${(album % 20) + 1}` }],
    year: 1960 + (album % 66),
    added_at: 1_765_000_000 - i * 60,
    duration_ms: 120_000 + (i % 240) * 1000,
    file_size: 4_000_000 + (i % 500) * 10_000,
    quality: { codec, bit_depth, sample_rate, bitrate, lossless, hires: bit_depth === 24 },
    replay_gain: { track_gain: -6.5, track_peak: 0.95, album_gain: -5.2, album_peak: 0.99 },
    rating: i % 6,
    favorite: i % 11 === 0,
    disabled: i % 97 === 0,
    plays: i % 40,
    last_played_at: i % 3 === 0 ? null : 1_765_000_000 - i * 30,
    disc: 1,
    number: (i % 12) + 1
  };
}

export function trackPages() {
  return Array.from({ length: TOTAL / PAGE }, (_, p) =>
    JSON.stringify({
      items: Array.from({ length: PAGE }, (_, i) => track(p * PAGE + i)),
      next: (p + 1) * PAGE < TOTAL ? String(p + 1) : null,
      total: TOTAL
    })
  );
}
