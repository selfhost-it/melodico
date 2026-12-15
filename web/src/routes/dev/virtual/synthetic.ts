/** Synthetic albums for the development page and the performance test of the virtual lists. */
export type SyntheticAlbum = {
  id: number;
  title: string;
  artist: string;
  year: number;
  tracks: number;
};

const words = [
  'Neon',
  'Lettere',
  'Low',
  'Glass',
  'Orbit',
  'Tide',
  'Nord',
  'Échos',
  'Velvet',
  'Zero'
];
const artists = ['Halcyon Drive', 'Ivo Petrenko Trio', 'Low Tide Choir', 'Marta Ruiz', 'Øresund'];

/**
 * `count` albums sorted by title, the same every time; a few start with a digit, and no title starts
 * with Q, X or Y.
 */
export function syntheticAlbums(count: number): SyntheticAlbum[] {
  const letters = 'ABCDEFGHIJKLMNOPRSTUVWZ';
  const albums = Array.from({ length: count }, (_, i) => {
    const prefix = i % 97 === 0 ? String(1990 + (i % 30)) : letters[i % letters.length];
    return {
      id: i,
      title: `${prefix}${words[i % words.length].toLowerCase()} ${words[(i * 7) % words.length]} ${i}`,
      artist: artists[i % artists.length],
      year: 1960 + (i % 65),
      tracks: 6 + (i % 14)
    };
  });
  return albums.sort((a, b) => a.title.localeCompare(b.title));
}
