<script lang="ts">
  import { createQuery, useQueryClient } from '@tanstack/svelte-query';
  import Button from '../components/Button.svelte';
  import FavoriteHeart from '../components/FavoriteHeart.svelte';
  import { m } from '../paraglide/messages';
  import { meQuery } from '../shell/session';
  import { radioKey } from './catalog';
  import {
    allPersonal,
    favoritesKey,
    favoritesQuery,
    personal,
    publish,
    setFavorite
  } from './mine';
  import StationForm from './StationForm.svelte';

  /**
   * The personal stations: the user's own, to change, and the published ones; the admin sees every
   * one and publishes them (docs/radio.md, "Personal stations").
   */
  const client = useQueryClient();
  const me = meQuery();
  const favorites = favoritesQuery();
  const admin = $derived(me.data?.role === 'admin');
  const key = [...radioKey, 'personal'];
  const list = createQuery(() => ({
    queryKey: [...key, admin],
    queryFn: async () =>
      admin
        ? (await allPersonal()).map((s) => ({ ...s, mine: s.owner_id === me.data?.id }))
        : await personal(),
    enabled: !!me.data
  }));
  /** The station being changed, or 'new'. */
  let editing = $state<string | null>(null);

  const refresh = () =>
    Promise.all([
      client.invalidateQueries({ queryKey: key }),
      client.invalidateQueries({ queryKey: favoritesKey })
    ]);
  const favorite = (id: string) => !!favorites.data?.some((f) => f.id === id);
</script>

<section aria-labelledby="radio-personal">
  <h3 id="radio-personal">{m.radio_personal_title()}</h3>
  {#if list.data?.length}
    <ul>
      {#each list.data as station (station.id)}
        <li>
          {#if editing === station.id}
            <StationForm
              {station}
              ondone={() => {
                editing = null;
                void refresh();
              }}
            />
          {:else}
            <span class="name">{station.name}</span>
            {#if station.published}<span class="badge">{m.radio_published()}</span>{/if}
            <FavoriteHeart
              pressed={favorite(station.id)}
              label={favorite(station.id)
                ? m.radio_unfavorite({ name: station.name })
                : m.radio_favorite({ name: station.name })}
              onchange={(on) => setFavorite(station.id, on).finally(refresh)}
            />
            {#if station.mine}
              <Button variant="ghost" onclick={() => (editing = station.id)}>
                {m.radio_edit({ name: station.name })}
              </Button>
            {/if}
            {#if admin}
              <Button
                variant="ghost"
                aria-pressed={station.published}
                onclick={() => publish(station.id, !station.published).finally(refresh)}
              >
                {m.radio_publish({ name: station.name })}
              </Button>
            {/if}
          {/if}
        </li>
      {/each}
    </ul>
  {:else if list.isSuccess}
    <p class="empty">{m.radio_personal_empty()}</p>
  {/if}
  {#if editing === 'new'}
    <StationForm
      ondone={() => {
        editing = null;
        void refresh();
      }}
    />
  {:else}
    <Button icon="plus" onclick={() => (editing = 'new')}>{m.radio_add()}</Button>
  {/if}
</section>

<style>
  h3 {
    margin: var(--space-6) 0 var(--space-2);
    font-size: var(--font-size-lg);
  }

  ul {
    margin: 0 0 var(--space-3);
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .name {
    flex: 1;
    min-width: 0;
    font-weight: 600;
  }

  .badge {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  .empty {
    color: var(--text-muted);
  }
</style>
