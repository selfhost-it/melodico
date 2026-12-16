import type { Locator, Page, Route } from '@playwright/test';
import { expect, signIn } from './fixtures';
import { albumId } from './library';

// A fake Deezer for the tests of "Metadati da Deezer": the browser answers the requests of the app to
// the server with recorded answers, so nothing leaves the machine.

/** Turns Deezer on or off in the server info the app reads. */
export async function deezerOn(page: Page, on: boolean): Promise<void> {
  await page.route('**/api/server/info', async (route) => {
    const response = await route.fetch();
    const json = (await response.json()) as { features?: Record<string, boolean> | null };
    const features = json.features && { ...json.features, deezer: on };
    await route.fulfill({ response, json: { ...json, features } });
  });
}

const result = (id: number, title: string, score: number, same: number, tracks: number) => ({
  id,
  title,
  artist: 'Lago Nero',
  release_date: '2019-05-10',
  record_type: 'album',
  label: 'Etichetta Sintetica',
  track_count: tracks,
  duration: 900,
  score,
  same_durations: same,
  has_cover: id === 1
});

export const found = [
  result(1, 'Due rive', 96, 4, 4),
  result(2, 'Due rive (Deluxe)', 71, 4, 7),
  result(3, 'Due rive (Live)', 38, 0, 4)
];

/** Answers the searches with `answers` in turn (the last one then on); returns the words asked for. */
export async function fakeDeezer(page: Page, ...answers: (unknown[] | 502)[]): Promise<string[]> {
  const asked: string[] = [];
  await deezerOn(page, true);
  // The icon of the app stands for the cover of the first result.
  await page.route('**/api/deezer/albums/*/cover?**', (route) =>
    route.fulfill({ contentType: 'image/png', path: 'static/icon-192.png' })
  );
  await page.route('**/api/albums/*/deezer/search', async (route: Route) => {
    const q = (route.request().postDataJSON() as { q?: string }).q ?? '';
    asked.push(q);
    const answer = answers[Math.min(asked.length, answers.length) - 1];
    if (answer === 502) {
      return route.fulfill({
        status: 502,
        json: { error: { code: 'deezer_unreachable', message: 'Deezer did not answer' } }
      });
    }
    await route.fulfill({ json: { query: q || 'Lago Nero Due rive', tracks: 4, results: answer } });
  });
  // Step 4: the import answers as the server does, for every file of the mapping.
  await page.route('**/api/albums/*/deezer/import', async (route: Route) => {
    const body = route.request().postDataJSON() as {
      deezer_album_id: number;
      use_cover: boolean;
      mapping: { deezer_track_id: number | null }[];
    };
    const title = found.find((f) => f.id === body.deezer_album_id)?.title ?? 'Due rive';
    const tracks = body.mapping.filter((m) => m.deezer_track_id !== null).length;
    await route.fulfill({
      json: { deezer_album_id: body.deezer_album_id, title, cover: body.use_cover, tracks }
    });
  });
  return asked;
}

/** Opens "Altre azioni" of the album page from the keyboard; returns its button. */
export async function albumMenu(page: Page, title = 'Due rive'): Promise<Locator> {
  const more = page.getByRole('button', { name: `Altre azioni per ${title}`, exact: true });
  await more.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menu')).toBeVisible();
  return more;
}

/** Picks the entry `name` of the open menu from the keyboard. */
export async function pickEntry(page: Page, name: string): Promise<void> {
  await page.getByRole('menuitem', { name, exact: true }).focus();
  await page.keyboard.press('Enter');
}

/** The page of "Due rive" with the panel opened from the keyboard, by "Cerca metadati" of its menu. */
export async function openPanel(page: Page): Promise<Locator> {
  await signIn(page);
  const id = await albumId(page, 'Due rive');
  await page.goto(`/albums/${id}`);
  await albumMenu(page);
  await pickEntry(page, 'Cerca metadati');
  const panel = page.getByRole('dialog', { name: 'Metadati da Deezer' });
  await expect(panel).toBeVisible();
  await expect(panel.getByRole('searchbox', { name: 'Parole da cercare su Deezer' })).toBeFocused();
  await expect(panel.getByText('melodico non è affiliato a Deezer.')).toBeVisible();
  return panel;
}

/** The panel at step 2, "Confronta" for the first result, reached from the keyboard. */
export async function compare(page: Page): Promise<Locator> {
  const panel = await openPanel(page);
  await expect(panel.getByRole('radio')).toHaveCount(3);
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(panel.getByRole('radio').first()).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(panel.getByRole('listitem').filter({ hasText: 'Confronta' })).toHaveAttribute(
    'aria-current',
    'step'
  );
  return panel;
}

type Mode = 'replace' | 'fill';

/** The answer of the server to the preview of "Due rive" against the Deezer album `id` in `mode`. */
export function preview(id: number, mode: Mode, fileCover = true) {
  const fill = mode === 'fill';
  const row = (field: string, file: string | null, deezer: string, outcome: string) => ({
    field,
    file,
    deezer,
    result: outcome === 'same' || outcome === 'kept' ? file : deezer,
    outcome
  });
  return {
    deezer_album_id: id,
    mode,
    file_cover: fileCover ? { width: 600, height: 600 } : null,
    deezer_cover: { width: 1000, height: 1000 },
    fields: [
      row('title', 'Due rive', 'Due rive', 'same'),
      row('artist', 'Lago Nero', 'Lago Nero', 'same'),
      row('release_date', '2019', '2019-05-10', fill ? 'kept' : 'replaced'),
      row('label', null, 'Etichetta Sintetica', 'added'),
      row('genres', 'Ambient', 'Elettronica', fill ? 'kept' : 'replaced'),
      row('track_count', '4', '4', 'same')
    ]
  };
}

/**
 * Answers the previews of step 2 (`fileCover`: whether the album has a cover); `fail` answers the
 * first ones with 502. Returns the bodies asked for.
 */
export async function fakePreview(
  page: Page,
  { fileCover = true, fail = 0 } = {}
): Promise<{ deezer_album_id: number; mode?: Mode }[]> {
  const asked: { deezer_album_id: number; mode?: Mode }[] = [];
  await page.route('**/api/albums/*/deezer/preview', async (route: Route) => {
    const body = route.request().postDataJSON() as { deezer_album_id: number; mode?: Mode };
    asked.push(body);
    if (asked.length <= fail) {
      return route.fulfill({
        status: 502,
        json: { error: { code: 'deezer_unreachable', message: 'Deezer did not answer' } }
      });
    }
    await route.fulfill({ json: preview(body.deezer_album_id, body.mode ?? 'replace', fileCover) });
  });
  return asked;
}

/**
 * The answer of the server to the matches of "Due rive" against a Deezer album `id`: `same`, every
 * title matches; `twins`, the first two files have the same name, as on two discs.
 */
export function matching(id: number, { same = false, twins = false } = {}) {
  const file = (
    track_id: number,
    name: string,
    duration: number,
    deezer: number | null,
    method: string
  ) => ({
    track_id,
    name,
    duration,
    deezer_track_id: deezer,
    method
  });
  const track = (n: number, title: string, duration: number) => ({
    id: 10 + n,
    title,
    duration,
    disc: 1,
    position: n
  });
  return {
    deezer_album_id: id,
    files: same
      ? [
          file(1, '01 - Prima.flac', 200, 11, 'same_title'),
          file(2, '02 - Seconda.flac', 240, 12, 'same_title'),
          file(3, '03 - Terza.flac', 305, 13, 'same_title'),
          file(4, '04 - Quarta.flac', 260, 14, 'same_title')
        ]
      : [
          file(1, twins ? '01.flac' : '01 - Prima.flac', 200, 11, 'same_title'),
          file(2, twins ? '01.flac' : 'traccia2.flac', 240, 12, 'same_duration'),
          file(3, 'audio_03.flac', 300, 13, 'duration_near'),
          file(4, 'bonus.flac', 500, null, 'none')
        ],
    tracks: [
      track(1, 'Prima', 200),
      track(2, 'Seconda', 240),
      track(3, 'Terza', 305),
      track(4, 'Quarta', 260)
    ]
  };
}

/**
 * Answers the matches of steps 2 and 3; `fail` answers the first ones with 502, `same` and `twins`
 * are those of `matching`. Returns the bodies asked for.
 */
export async function fakeMatch(
  page: Page,
  { fail = 0, same = false, twins = false } = {}
): Promise<{ deezer_album_id: number }[]> {
  const asked: { deezer_album_id: number }[] = [];
  await page.route('**/api/albums/*/deezer/match', async (route: Route) => {
    const body = route.request().postDataJSON() as { deezer_album_id: number };
    asked.push(body);
    if (asked.length <= fail) {
      return route.fulfill({
        status: 502,
        json: { error: { code: 'deezer_unreachable', message: 'Deezer did not answer' } }
      });
    }
    await route.fulfill({ json: matching(body.deezer_album_id, { same, twins }) });
  });
  return asked;
}
