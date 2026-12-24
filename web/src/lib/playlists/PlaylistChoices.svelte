<script lang="ts">
  import { createQuery } from '@tanstack/svelte-query';
  import type { Target } from '../actions/menus';
  import { api, keys } from '../api';
  import type { MenuItem } from '../components/menu';
  import MenuItems from '../components/MenuItems.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { tracksOf } from '../player/sources';
  import { addTracks, change, createPlaylist, failed, myNames, removeAt } from './edit';
  import { freeName } from './meta';
  import { playlistsQuery } from './queries';

  /**
   * The submenu "Aggiungi a playlist" of a track or an album: "Nuova playlist" with
   * it, then the playlists of the user. A track ticks the playlists that hold it, and a tick adds it
   * or takes it out; the smart ones fill themselves, so they stay disabled.
   */
  let { target }: { target: Target } = $props();

  const lists = playlistsQuery();
  const mine = $derived((lists.data ?? []).filter((p) => p.mine));
  const manual = $derived(mine.filter((p) => p.kind === 'manual'));
  const trackId = $derived(target.kind === 'track' ? target.track.id : undefined);
  const title = $derived(
    target.kind === 'track'
      ? target.track.title
      : target.kind === 'album'
        ? target.title
        : target.name
  );

  // Where the track is in each manual playlist of the user: one page per playlist, while open.
  const holding = createQuery(() => ({
    queryKey: [...keys.playlists, 'holding', trackId, manual.map((p) => p.id)],
    queryFn: async ({ signal }) => {
      const track = trackId;
      const entries = await Promise.all(
        manual.map(async ({ id }) => {
          const { data } = await api.GET('/api/playlists/{id}', {
            signal,
            params: { path: { id } }
          });
          const positions = (data?.tracks ?? [])
            .filter((e) => e.track_id === track)
            .map((e) => e.position);
          return [id, positions] as const;
        })
      );
      return Object.fromEntries(entries) as Record<number, number[]>;
    },
    // The cached list stays successful while its account check is paused.
    enabled: trackId !== undefined && lists.isEnabled && lists.isSuccess
  }));

  const ids = async () =>
    target.kind === 'track'
      ? [target.track.id]
      : (await tracksOf({ kind: target.kind, id: target.id, target: target.id })).map((t) => t.id);

  async function create() {
    const name = freeName(m.playlist_new(), myNames());
    try {
      const tracks = await ids();
      await createPlaylist(name, tracks);
      toast(m.playlist_created_with({ name, count: tracks.length }));
    } catch (e) {
      failed(e);
    }
  }

  async function add(id: number, name: string) {
    const tracks = await ids();
    if (await change(() => addTracks(id, tracks))) toast(m.playlist_added_to({ name, title }));
  }

  async function remove(id: number, name: string, positions: number[]) {
    // The last time it was added goes first.
    const at = positions[positions.length - 1];
    if (await change(() => removeAt(id, at))) toast(m.playlist_removed_from({ name, title }));
  }

  const items: MenuItem[] = $derived([
    { label: m.playlist_new(), icon: 'plus', onSelect: () => void create() },
    ...(mine.length ? [{ separator: true } as const] : []),
    ...mine.map((p): MenuItem => {
      if (p.kind === 'smart') {
        return { label: p.name, hint: m.playlist_smart_hint(), onSelect: () => {}, disabled: true };
      }
      const hint = m.tracks_count({ count: p.track_count });
      if (trackId === undefined)
        return { label: p.name, hint, onSelect: () => void add(p.id, p.name) };
      const positions = holding.data?.[p.id] ?? [];
      const held = positions.length > 0;
      return {
        label: p.name,
        hint,
        checked: held,
        disabled: !holding.isSuccess,
        onSelect: () => void (held ? remove(p.id, p.name, positions) : add(p.id, p.name))
      };
    })
  ]);
</script>

<MenuItems {items} />
