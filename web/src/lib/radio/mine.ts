import { createQuery } from '@tanstack/svelte-query';
import { api } from '../api';
import type { components } from '../api/schema';
import { ApiError } from '../api/errors';
import { m } from '../paraglide/messages';
import { radioKey, type Place, type Station } from './catalog';

export type Personal = components['schemas']['PersonalStation'];
export type Fields = components['schemas']['CustomStationFields'];
export type Surprise = components['schemas']['RadioSurprise'];
export type Found = { places: Place[]; stations: Station[] };

const fail = (error: unknown) => {
  throw error;
};

export const favoritesKey = [...radioKey, 'favorites'];

/** The favorites of the user, in order; call it while a component starts. */
export const favoritesQuery = () =>
  createQuery(() => ({ queryKey: favoritesKey, queryFn: favorites }));

/** The favorites of the user, in order. */
export async function favorites(): Promise<Station[]> {
  const { data, error } = await api.GET('/api/radio/favorites');
  return data ?? fail(error);
}

export async function setFavorite(id: string, on: boolean): Promise<void> {
  const options = { params: { path: { id } } };
  if (on) await api.PUT('/api/radio/favorites/{id}', options);
  else await api.DELETE('/api/radio/favorites/{id}', options);
}

/** `ids` first, in that order. */
export async function reorder(ids: string[]): Promise<void> {
  await api.PUT('/api/radio/favorites', { body: { stations: ids } });
}

/** The personal stations of the user, and the published ones. */
export async function personal(): Promise<Personal[]> {
  const { data, error } = await api.GET('/api/radio/custom-stations');
  return data ?? fail(error);
}

/** Every personal station, for the admin, who publishes them. */
export async function allPersonal(): Promise<components['schemas']['CustomStation'][]> {
  const { data, error } = await api.GET('/api/admin/radio/custom-stations');
  return data ?? fail(error);
}

/** Adds a station, or changes station `id`; a new one goes to the favorites. */
export async function savePersonal(id: string | undefined, fields: Fields): Promise<Personal> {
  if (id) {
    const { data } = await api.PUT('/api/radio/custom-stations/{id}', {
      params: { path: { id } },
      body: fields
    });
    return data!;
  }
  const { data } = await api.POST('/api/radio/custom-stations', { body: fields });
  await setFavorite(data!.id, true);
  return data!;
}

export async function publish(id: string, published: boolean): Promise<void> {
  await api.PUT('/api/admin/radio/custom-stations/{id}', {
    params: { path: { id } },
    body: { published }
  });
}

/** Why a station could not be kept, in the language of the interface. */
export function stationError(error: unknown): string {
  const code = error instanceof ApiError ? error.code : '';
  if (code === 'hls_not_supported') return m.radio_error_hls();
  if (code === 'station_unavailable') return m.radio_error_unavailable();
  if (code === 'invalid_request') return m.radio_error_invalid();
  return m.radio_error_other();
}

/** A station never heard, or null once the user has heard them all. */
export async function surprise(): Promise<Surprise | null> {
  try {
    const { data } = await api.GET('/api/radio/surprise');
    return data!;
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) return null;
    throw error;
  }
}

/** The places and the stations whose name holds `q`. */
export async function search(q: string): Promise<Found> {
  const { data, error } = await api.GET('/api/radio/search', { params: { query: { q } } });
  return data ?? fail(error);
}
