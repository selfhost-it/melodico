import { createQuery } from '@tanstack/svelte-query';
import { api, ApiError, keys, queryClient } from '../api';
import type { components } from '../api/schema';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';

// The AI settings of the server (docs/ai.md): the costs accepted for each provider and the
// provider and model of each function. The keys live in the environment, never here.

export type AiSettings = components['schemas']['AiSettings'];
export type AiProvider = components['schemas']['AiProvider'];
export type AiFunction = components['schemas']['AiFunction'];
export type AiProviderName = components['schemas']['AiProviderName'];
export type AiFunctionName = components['schemas']['AiFunctionName'];

/** The names of the providers: brands, the same in every language. */
export const providerNames: Record<AiProviderName, string> = {
  openai: 'OpenAI',
  google: 'Google Gemini',
  anthropic: 'Anthropic',
  xai: 'xAI (Grok)',
  moonshot: 'Moonshot (Kimi)',
  ollama: 'Ollama'
};

export const functionNames: Record<AiFunctionName, () => string> = {
  track_match: m.settings_ai_track_match,
  smart_from_text: m.settings_ai_smart_from_text,
  cover_prompt: m.settings_ai_cover_prompt,
  cover_image: m.settings_ai_cover_image
};

const aiKey = ['admin-ai'];

/** The body of an answer: the client throws on every answer that is not ok (api/client.ts). */
const body = <T>(answer: { data?: T }) => answer.data as T;

/** The AI settings, for an admin. */
export const aiQuery = () =>
  createQuery(() => ({
    queryKey: aiKey,
    queryFn: async () => body(await api.GET('/api/admin/ai'))
  }));

/** The models of `provider`, read from it by the server: only once a provider is picked. */
export const modelsQuery = (provider: () => AiProviderName | null, image: () => boolean) =>
  createQuery(() => ({
    queryKey: [...aiKey, 'models', provider(), image()],
    queryFn: async () =>
      body(
        await api.GET('/api/admin/ai/models/{provider}', {
          params: { path: { provider: provider()! }, query: { image: image() } }
        })
      ),
    enabled: provider() !== null,
    retry: false,
    staleTime: 5 * 60_000
  }));

/**
 * Sends a change and shows the settings that come back; a failure gets a toast. `features.ai` and
 * `features.ai_cover` of the server info may change with it.
 */
async function change(request: Promise<{ data?: AiSettings }>): Promise<void> {
  try {
    queryClient.setQueryData(aiKey, body(await request));
    toast(m.settings_saved());
  } catch (error) {
    // A 403 has its toast already (api/errors.ts).
    if (!(error instanceof ApiError && error.status === 403)) toast(m.save_failed());
    await queryClient.invalidateQueries({ queryKey: aiKey });
  }
  await queryClient.invalidateQueries({ queryKey: keys.server });
}

/** Ticks or unticks "the costs are charged to the key holder". */
export const setCosts = (provider: AiProviderName, accepted: boolean) =>
  change(
    api.PUT('/api/admin/ai/costs/{provider}', {
      params: { path: { provider } },
      body: { accepted }
    })
  );

/** Gives `fn` the model `model` of `provider`. */
export const setFunction = (fn: AiFunctionName, provider: AiProviderName, model: string) =>
  change(
    api.PUT('/api/admin/ai/functions/{function}', {
      params: { path: { function: fn } },
      body: { provider, model }
    })
  );

/** Turns `fn` off. */
export const clearFunction = (fn: AiFunctionName) =>
  change(api.DELETE('/api/admin/ai/functions/{function}', { params: { path: { function: fn } } }));

const errors: Record<string, () => string> = {
  ai_user_limit: m.ai_user_limit,
  ai_server_limit: m.ai_server_limit,
  ai_unavailable: m.ai_unavailable,
  provider_error: m.ai_provider_error
};

/** The message of an error of an AI call (docs/ai.md), or null if it is not one. */
export function aiErrorMessage(error: unknown): string | null {
  return error instanceof ApiError && Object.hasOwn(errors, error.code)
    ? errors[error.code]()
    : null;
}

/**
 * Whether `me` may use the AI features: a provider configured with its costs accepted (`features` of
 * the server info) and the permission "Usare le funzioni AI".
 */
export function aiAllowed(
  me: { permissions: string[] } | undefined,
  features: { ai: boolean } | null | undefined
): boolean {
  return !!features?.ai && !!me?.permissions.includes('use_ai');
}
