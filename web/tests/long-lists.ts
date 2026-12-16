import type { Page } from '@playwright/test';

// A long library for the pages of the lists: the test library (tests/server.sh) has few albums.

/** The genres of the library, enough for several rows of chips on a phone. */
export const genres = [
  'Ambient',
  'Blues',
  'Classica',
  'Cantautori',
  'Elettronica',
  'Folk',
  'Funk',
  'Hip hop',
  'Jazz',
  'Metal',
  'Pop',
  'Rock progressivo'
];

const letter = (n: number) => String.fromCharCode(65 + Math.floor(n / 24));

/** 624 items, 24 for each letter and 52 for each genre, in the order of their letter. */
const numbers = Array.from({ length: 624 }, (_, n) => n);

/** Holds the answers to the requests for `url` until the function it returns is called. */
export async function hold(page: Page, url: string): Promise<() => void> {
  let answer = () => {};
  const held = new Promise<void>((resolve) => (answer = resolve));
  await page.route(url, async (route) => {
    await held;
    await route.fallback();
  });
  return answer;
}

/** Answers the requests of the Albums page with 624 albums of 12 genres, or with the first `count`. */
export async function longLibrary(page: Page, count = numbers.length): Promise<void> {
  await page.route('**/api/library/summary', (route) =>
    route.fulfill({
      json: { albums: 624, tracks: 6240, duration_ms: 57 * 3_600_000, artists: 624 }
    })
  );
  await page.route('**/api/genres', (route) =>
    route.fulfill({
      json: genres.map((name, i) => ({ id: i + 1, name, album_count: 52, track_count: 520 }))
    })
  );
  await page.route('**/api/albums?*', (route) => {
    const genre = Number(new URL(route.request().url()).searchParams.get('genre'));
    const items = numbers
      .slice(0, count)
      .filter((n) => !genre || n % genres.length === genre - 1)
      .map((n) => ({
        id: n + 1,
        title: `${letter(n)}lbum ${n}`,
        artist: `Artista ${n}`,
        artist_id: n + 1,
        year: 1960 + (n % 60),
        track_count: 10,
        duration_ms: 2_400_000,
        plays: 0,
        favorite: false
      }));
    return route.fulfill({ json: { items, next: null, total: items.length } });
  });
}

/** Answers the requests of the Artists page with 624 artists of 12 genres, 5 with a picture. */
export async function longArtists(page: Page): Promise<void> {
  await longLibrary(page);
  await page.route('**/api/images/artist/**', (route) =>
    route.fulfill({
      contentType: 'image/svg+xml',
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="4" height="5"/>'
    })
  );
  await page.route('**/api/artists?*', (route) =>
    route.fulfill({
      json: {
        items: numbers.map((n) => ({
          id: n + 1,
          name: `${letter(n)}rtista ${n}`,
          genre: genres[n % genres.length],
          album_count: 1,
          track_count: 10,
          plays: 0,
          added_at: 1_700_000_000,
          image: n < 5 ? 'v1' : null
        })),
        next: null,
        total: 624
      }
    })
  );
}
