import { m } from '../paraglide/messages';

/**
 * The name of an artist as the app shows it. Names from the library are data, except the special
 * artist of compilations, "Various Artists" (docs/scan.md): its name never changes, and the app says
 * it in the language of the user, "Artisti vari" in Italian.
 */
export function artistName(name: string): string;
export function artistName(name: string | null | undefined): string | null | undefined;
export function artistName(name: string | null | undefined): string | null | undefined {
  const various = name?.trim().replace(/\s+/g, ' ').toLowerCase() === 'various artists';
  return various ? m.artist_various() : name;
}
