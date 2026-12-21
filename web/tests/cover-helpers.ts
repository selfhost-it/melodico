import type { Page } from '@playwright/test';
import type { Panel } from '../src/lib/playlists/cover';
import { expect } from './fixtures';

export const headers = { 'sec-fetch-site': 'same-origin' };

export async function makePlaylist(page: Page, name = 'In macchina') {
  const made = await page.request.post('/api/playlists', { data: { name }, headers });
  expect(made.status()).toBe(201);
  return ((await made.json()) as { id: number }).id;
}

export async function covers(page: Page, id: number) {
  const response = await page.request.get(`/api/playlists/${id}/covers`);
  expect(response.ok()).toBe(true);
  return (await response.json()) as Panel;
}

export async function png(page: Page, size = 640, color = '#4859ba') {
  const bytes = await page.evaluate(
    async ({ size, color }) => {
      const canvas = new OffscreenCanvas(size, size);
      const ctx = canvas.getContext('2d')!;
      const background = ctx.createLinearGradient(0, 0, size, size);
      background.addColorStop(0, color);
      background.addColorStop(1, '#0b1530');
      ctx.fillStyle = background;
      ctx.fillRect(0, 0, size, size);
      const light = ctx.createRadialGradient(
        size * 0.7,
        size * 0.3,
        0,
        size * 0.7,
        size * 0.3,
        size * 0.36
      );
      light.addColorStop(0, '#f2c14e');
      light.addColorStop(1, 'rgba(242,193,78,0)');
      ctx.fillStyle = light;
      ctx.fillRect(0, 0, size, size);
      return [...new Uint8Array(await (await canvas.convertToBlob()).arrayBuffer())];
    },
    { size, color }
  );
  return Buffer.from(bytes);
}

export async function mosaic(page: Page, id: number) {
  const ids = new Map<number, number>();
  await expect
    .poll(async () => {
      const answer = await page.request.get('/api/tracks?limit=500');
      const { items } = (await answer.json()) as {
        items: { album_id: number; id: number; cover_hash?: string }[];
      };
      for (const t of items) if (t.cover_hash) ids.set(t.album_id, t.id);
      return ids.size;
    })
    .toBeGreaterThanOrEqual(4);
  const tracks = [...ids.values()].slice(0, 4);
  const response = await page.request.post(`/api/playlists/${id}/tracks`, {
    data: { tracks },
    headers
  });
  expect(response.ok()).toBe(true);
}

export async function openPanel(page: Page, id: number) {
  await page.goto(`/playlists/${id}`);
  await page.getByRole('button', { name: 'Cambia copertina' }).click();
  const dialog = page.getByRole('dialog', { name: 'Copertina della playlist' });
  await expect(dialog.getByRole('radiogroup')).toBeVisible();
  return dialog;
}
