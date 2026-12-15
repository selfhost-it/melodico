import type { components } from '../api/schema';
import { m } from '../paraglide/messages';

type Track = components['schemas']['Track'];
type Named = components['schemas']['Named'];

const names = (list: Named[]) => list.map((a) => a.name).join(', ');

/**
 * How a collaboration of the artist `id` reads ("Collaborazioni"): as a guest,
 * "Ospite" and the main artists with the album; as a main artist on an album of another artist,
 * the album with its year, and "Con …" the other artists of the track, if any.
 */
export function collaboration(track: Track, id: number): { kind?: string; line: string } {
  if (track.guests.some((a) => a.id === id)) {
    const line = [names(track.artists), track.album].filter(Boolean).join(' · ');
    return { kind: m.artist_collab_guest(), line };
  }
  const others = [...track.artists, ...track.guests].filter((a) => a.id !== id);
  const line = track.year ? `${track.album} · ${track.year}` : track.album;
  return { kind: others.length ? m.artist_collab_with({ names: names(others) }) : undefined, line };
}

/** The cover of the album of a track, of any artist: no request for a missing cover. */
export function trackCover(track: Track): string | undefined {
  const hash = track.cover_hash;
  return hash ? `/api/images/album/${track.album_id}?size=128&v=${hash}` : undefined;
}
