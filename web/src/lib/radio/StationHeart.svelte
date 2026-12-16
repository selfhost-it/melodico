<script lang="ts">
  import { useQueryClient } from '@tanstack/svelte-query';
  import FavoriteHeart from '../components/FavoriteHeart.svelte';
  import { m } from '../paraglide/messages';
  import { meQuery } from '../shell/session';
  import type { Station } from './catalog';
  import { favoritesKey, favoritesQuery, setFavorite } from './mine';

  /** The favorite heart of a station; a listener has none. */
  let { station }: { station: Station } = $props();
  const client = useQueryClient();
  const me = meQuery();
  const favorites = favoritesQuery();
  const favorite = $derived(!!favorites.data?.some((f) => f.id === station.id));

  async function favor(pressed: boolean) {
    await setFavorite(station.id, pressed).finally(() =>
      client.invalidateQueries({ queryKey: favoritesKey })
    );
  }
</script>

{#if me.data && me.data.role !== 'listener'}
  <FavoriteHeart
    pressed={favorite}
    label={favorite
      ? m.radio_unfavorite({ name: station.name })
      : m.radio_favorite({ name: station.name })}
    onchange={favor}
  />
{/if}
