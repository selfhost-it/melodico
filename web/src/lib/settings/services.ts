import { providerNames } from '../ai/ai';
import type { components } from '../api/schema';
import { m } from '../paraglide/messages';
import type { Settings } from './settings';

export type Connection = components['schemas']['Connection'];
export const states = {
  ok: m.service_active,
  error: m.service_error,
  not_configured: m.service_unconfigured,
  off: m.service_off
};

export interface Service {
  id: string;
  title: string;
  state: keyof typeof states;
  message: string;
  detail: string;
}

export function connectionMessage({ state, message }: Connection) {
  if (state === 'ok') return m.service_success();
  if (state === 'error') return message || m.service_failure();
  return m.service_unused();
}

export function serviceCards(
  connections: Connection[],
  settings: Pick<Settings, 'deezer' | 'openlibrary'>
): Service[] {
  const cards: Service[] = [];
  function add(id: string, title: string) {
    const item = connections.find((c) => c.name === id);
    if (!item) return;
    const optional = item.optional_variables?.length;
    cards.push({
      id,
      title,
      state: item.state,
      message: connectionMessage(item),
      detail:
        m.service_variables({ count: item.variables.length }) +
        (optional ? ' ' + m.service_optional({ count: optional }) : '')
    });
  }

  add('oidc', m.service_authentik());
  // Metadata providers have local switches. Never contact them to check their status.
  cards.push({
    id: 'deezer',
    title: m.settings_deezer(),
    state: settings.deezer.enabled ? 'ok' : 'off',
    message: settings.deezer.enabled ? m.service_deezer_on() : m.service_deezer_off(),
    detail: m.service_no_key()
  });
  cards.push({
    id: 'openlibrary',
    title: m.settings_openlibrary(),
    state: settings.openlibrary.enabled ? 'ok' : 'off',
    message: settings.openlibrary.enabled
      ? m.service_openlibrary_on()
      : m.service_openlibrary_off(),
    detail: m.service_no_key()
  });
  for (const [id, title] of Object.entries(providerNames)) add(id, title);
  return cards;
}
