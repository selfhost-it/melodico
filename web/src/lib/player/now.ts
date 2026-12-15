import type { components } from '../api/schema';
import type { QueueTrack } from './queue.svelte';

type Quality = components['schemas']['Quality'];

/** The names of the codecs, as the server writes the format of an album (crates/melodico-scanner, summary.rs). */
const codecs: Record<string, string> = {
  flac: 'FLAC',
  alac: 'ALAC',
  aac: 'AAC',
  mp3: 'MP3',
  opus: 'Opus',
  vorbis: 'Vorbis',
  pcm: 'PCM'
};

/** Hertz as kilohertz without trailing zeros: 96000 is "96", 44100 is "44.1". */
const khz = (rate: number) => String(rate / 1000);

/**
 * The format of a track as the island shows it: "FLAC 24/96" for lossless, "MP3 320" for lossy, the
 * codec alone when the rest is unknown.
 */
export function formatQuality(quality: Quality | undefined): string {
  if (!quality) return '';
  const label = codecs[quality.codec] ?? quality.codec.toUpperCase();
  const { bit_depth: depth, sample_rate: rate, bitrate } = quality;
  if (quality.lossless) return depth && rate ? `${label} ${depth}/${khz(rate)}` : label;
  return bitrate ? `${label} ${bitrate}` : label;
}

/** The main artists of a track, as the tags give them. */
export function artistsOf(track: QueueTrack): string {
  return (track.artists ?? []).map((a) => a.name).join(', ');
}

/** The cover of the album of `track` (GET /api/images/album/{id}); none when the album has none. */
export function coverOf(track: QueueTrack, size: 64 | 256 | 512): string | undefined {
  const { album_id: id, cover_hash: hash } = track;
  return id && hash ? `/api/images/album/${id}?size=${size}&v=${hash}` : undefined;
}
