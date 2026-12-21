import type { Quality } from '../users/rights';

/** The container of Opus the browser plays, as GET /api/tracks/{id}/stream takes it (docs/streaming.md). */
export type Opus = 'ogg' | 'webm' | 'none';

/** What the browser plays: its container of Opus, and the formats of the scan it cannot decode. */
export type Support = { opus: Opus; unplayable: string[] };

type Audio = Pick<HTMLMediaElement, 'canPlayType'>;

/**
 * The formats of the scan, as the server names them (`melodico_media::policy::format`), with the
 * media type `canPlayType` asks about for each.
 */
const FORMATS: Record<string, string> = {
  flac: 'audio/flac',
  alac: 'audio/mp4; codecs="alac"',
  aac: 'audio/mp4; codecs="mp4a.40.2"',
  mp3: 'audio/mpeg',
  opus: 'audio/ogg; codecs="opus"',
  vorbis: 'audio/ogg; codecs="vorbis"',
  wav: 'audio/wav',
  aiff: 'audio/aiff',
  wavpack: 'audio/x-wavpack',
  ape: 'audio/x-ape'
};

/** Which container of Opus `audio` plays: Ogg first, WebM for Safari, else none. */
export function opusSupport(audio: Audio): Opus {
  if (audio.canPlayType('audio/ogg; codecs="opus"')) return 'ogg';
  if (audio.canPlayType('audio/webm; codecs="opus"')) return 'webm';
  return 'none';
}

/**
 * What `audio` plays. A format for which `canPlayType` answers nothing goes to the server as
 * `unplayable`, and the server transcodes it: Chrome and Firefox decode no ALAC or AIFF.
 */
export function support(audio: Audio): Support {
  const unplayable = Object.keys(FORMATS).filter((name) => !audio.canPlayType(FORMATS[name]));
  return { opus: opusSupport(audio), unplayable };
}

/** The server enforces the user's maximum even for a higher requested quality. */
export function streamUrl(
  id: number,
  formats: Support,
  offset = 0,
  quality: Quality = 'original'
): string {
  return `/api/tracks/${id}/stream?${streamQuery(formats, offset, quality)}`;
}

export function streamQuery(
  { opus, unplayable }: Support,
  offset = 0,
  quality: Quality = 'original'
): string {
  const query = new URLSearchParams({ quality: quality === 'original' ? 'auto' : quality, opus });
  if (unplayable.length) query.set('unplayable', unplayable.join(','));
  if (offset > 0) query.set('offset', offset.toFixed(3));
  return query.toString();
}
