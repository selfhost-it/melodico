import type { Page } from '@playwright/test';
import type { Panel, CoverImage } from '../src/lib/playlists/cover';
import { newUser } from './accounts';
import { expect, serverInfo } from './fixtures';
import { makePlaylist, headers, mosaic, openPanel, png } from './cover-helpers';

export const draft = 'Una strada nella notte, luci sfocate, toni blu.';

type Failure = 'invalid_key' | 'refused' | 'timeout' | 'ai_user_limit';

type Options = {
  used?: number;
  limit?: number;
  withAlbums?: boolean;
  activeAi?: boolean;
  failures?: readonly Failure[];
};

// Only suggestions, image generation and their metadata are simulated.
// Saving, reading, choosing and deleting the images go through the real server.
export async function setup(
  page: Page,
  { used = 3, limit = 10, withAlbums = false, activeAi = false, failures = [] }: Options = {}
) {
  await serverInfo(page, { features: { ai: true, ai_cover: true, radio: false, deezer: false } });
  await newUser(page, 'cover-ai', 'admin');
  const id = await makePlaylist(page);
  if (withAlbums) await mosaic(page, id);
  const path = `/api/playlists/${id}/covers`;
  const images = new Map<number, CoverImage>();
  if (activeAi) {
    const data = await png(page, 640, '#933842');
    const saved = await page.request.post(path + '/upload', { headers, data });
    expect(saved.status()).toBe(201);
    const image = (await saved.json()) as CoverImage;
    images.set(image.id, { ...image, source: 'ai', description: draft });
    const applied = await page.request.put(`/api/playlists/${id}/cover`, {
      headers,
      data: { mode: 'image', image_id: image.id }
    });
    expect(applied.status()).toBe(204);
  }
  const prompt = Promise.withResolvers<void>();
  const generation = Promise.withResolvers<void>();
  const sent: unknown[] = [];
  await page.route(`**/api/playlists/${id}/cover/prompt?lang=it`, async (route) => {
    await prompt.promise;
    await route.fulfill({ json: { prompt: draft, refined: false } });
  });
  await page.route(`**${path}`, async (route) => {
    const response = await route.fetch();
    const data = (await response.json()) as Panel;
    data.images = data.images.map((row) => images.get(row.id) ?? row);
    if (data.cover_id && images.has(data.cover_id)) data.cover_kind = 'ai';
    data.usage = { used: used + images.size, limit };
    await route.fulfill({ response, json: data });
  });
  const data = failures.length ? undefined : await png(page);
  await page.route(`**${path}/generate`, async (route) => {
    const body = route.request().postDataJSON() as { description: string };
    const failure = failures[sent.length];
    sent.push(body);
    await generation.promise;
    if (failure) {
      const limited = failure === 'ai_user_limit';
      await route.fulfill({
        status: limited ? 429 : 502,
        json: {
          error: {
            code: limited ? failure : 'provider_error',
            message: 'failed',
            details: { reason: failure }
          }
        }
      });
      return;
    }
    if (!data) throw new Error('Unexpected generation request after the configured failures');
    const result = await page.request.post(path + '/upload', { headers, data });
    expect(result.status()).toBe(201);
    const saved = (await result.json()) as CoverImage;
    const image = { ...saved, source: 'ai', description: body.description };
    images.set(saved.id, image);
    await route.fulfill({ status: 201, json: image });
  });
  const dialog = await openPanel(page, id);
  if (!activeAi) {
    await expect(dialog.getByRole('note')).toHaveCount(0);
    await dialog.getByRole('radio', { name: /Generata con l’AI/ }).click();
  }
  const input = dialog.getByRole('textbox', { name: 'Descrizione dell’immagine' });
  const generate = dialog.getByRole('button', { name: 'Genera', exact: true });
  const apply = dialog.getByRole('button', { name: 'Usa questa copertina' });
  return { id, dialog, input, generate, apply, prompt, generation, sent };
}
