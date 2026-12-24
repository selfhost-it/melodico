import { createQuery } from '@tanstack/svelte-query';
import type { components } from '../api/schema';
import { api } from '../api';
import { booksEnabled, booksKey } from '../audiobooks/api';

export const authorsKey = [...booksKey, 'authors'];

export function authorsQuery(enabled = () => true) {
  return createQuery(() => ({
    queryKey: authorsKey,
    enabled: booksEnabled(enabled()),
    queryFn: async ({ signal }) =>
      (await api.GET('/api/audiobooks/authors', { signal })).data!.items
  }));
}

export const authorImage = (id: number, size: 64 | 128 | 256 | 512, version: string) =>
  `/api/audiobooks/authors/${id}/image?size=${size}&v=${encodeURIComponent(version)}`;

export function authorQuery(id: () => number, enabled: () => boolean) {
  return createQuery(() => {
    const path = { id: id() };
    return {
      queryKey: [...authorsKey, path.id],
      enabled: booksEnabled(enabled()),
      queryFn: async ({ signal }) =>
        (await api.GET('/api/audiobooks/authors/{id}', { params: { path }, signal })).data!
    };
  });
}

export function similarQuery(id: () => number, enabled: () => boolean) {
  return createQuery(() => {
    const path = { id: id() };
    return {
      queryKey: [...authorsKey, path.id, 'similar'],
      enabled: booksEnabled(enabled()),
      queryFn: async ({ signal }) =>
        (await api.GET('/api/audiobooks/authors/{id}/similar', { params: { path }, signal })).data!
    };
  });
}

export async function editAuthor(id: number, body: components['schemas']['AudiobookAuthorEdit']) {
  return (await api.PATCH('/api/audiobooks/authors/{id}', { params: { path: { id } }, body }))
    .data!;
}

export async function uploadAuthorImage(id: number, file: Blob) {
  await api.PUT('/api/audiobooks/authors/{id}/image', {
    params: { path: { id } },
    body: file as never,
    bodySerializer: (body: unknown) => body as Blob,
    headers: { 'Content-Type': file.type }
  });
}

export async function removeAuthorImage(id: number) {
  await api.DELETE('/api/audiobooks/authors/{id}/image', { params: { path: { id } } });
}

export function authorMetadataQuery(id: () => number, enabled: () => boolean) {
  return createQuery(() => {
    const path = { id: id() };
    return {
      queryKey: [...authorsKey, path.id, 'metadata'],
      enabled: booksEnabled(enabled()),
      queryFn: async ({ signal }) =>
        (await api.GET('/api/audiobooks/authors/{id}/metadata', { params: { path }, signal })).data!
    };
  });
}
