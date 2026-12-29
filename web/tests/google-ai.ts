import type { Page } from '@playwright/test';

export const googleText = 'models/gemini-2.5-flash';
export const googleReplacement = 'gemini-2.5-pro';
export const googleImage = 'gemini-2.5-flash-image';

/** A configured Google provider. Only explicit writes change the assignments across reloads. */
export async function googleAi(page: Page, saved: Record<string, string> = {}) {
  const ai = {
    saved,
    models: [googleText, googleReplacement] as string[] | null,
    writes: [] as unknown[]
  };
  const settings = () => ({
    providers: [
      { name: 'google', configured: true, images: true, costs: { by: 'admin', at: 1_765_000_000 } }
    ],
    functions: ['track_match', 'smart_from_text', 'cover_prompt', 'cover_image'].map((name) => ({
      name,
      image: name === 'cover_image',
      provider: saved[name] ? 'google' : null,
      model: saved[name] ?? null
    }))
  });
  await page.route('**/api/admin/connections', (route) =>
    route.fulfill({
      json: [
        { name: 'google', variables: ['MELODICO_AI__GOOGLE__API_KEY'], state: 'ok', message: null }
      ]
    })
  );
  await page.route('**/api/admin/ai', (route) => route.fulfill({ json: settings() }));
  await page.route('**/api/admin/ai/models/google*', (route) => {
    const image = new URL(route.request().url()).searchParams.get('image') === 'true';
    if (image) return route.fulfill({ json: [googleImage] });
    if (ai.models) return route.fulfill({ json: ai.models });
    return route.fulfill({
      status: 502,
      json: { error: { code: 'provider_error', message: 'unavailable' } }
    });
  });
  await page.route('**/api/admin/ai/functions/*', (route) => {
    const request = route.request();
    const name = new URL(request.url()).pathname.split('/').pop()!;
    const method = request.method();
    if (method === 'DELETE') {
      ai.writes.push({ method, name });
      delete saved[name];
    } else {
      const body = request.postDataJSON() as { provider: string; model: string };
      ai.writes.push({ method, name, body });
      saved[name] = body.model;
    }
    return route.fulfill({ json: settings() });
  });
  return ai;
}
