<script lang="ts">
  import { useQueryClient } from '@tanstack/svelte-query';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { m } from '../paraglide/messages';
  import { favoritesKey, favoritesQuery, reorder, setFavorite } from './mine';
  import PersonalStations from './PersonalStations.svelte';

  /** "Gestisci": the order of the favorites, and the personal stations. */
  let open = $state(false);
  const client = useQueryClient();
  const favorites = favoritesQuery();
  const list = $derived(favorites.data ?? []);
  const refresh = () => client.invalidateQueries({ queryKey: favoritesKey });

  async function move(i: number, by: number) {
    const ids = list.map((s) => s.id);
    [ids[i], ids[i + by]] = [ids[i + by], ids[i]];
    await reorder(ids).finally(refresh);
  }
</script>

<Dialog bind:open title={m.radio_manage_title()} closeLabel={m.radio_manage_close()}>
  {#snippet trigger(props)}
    <Button variant="ghost" {...props}>{m.radio_manage()}</Button>
  {/snippet}
  <section aria-labelledby="radio-manage-favorites">
    <h3 id="radio-manage-favorites">{m.radio_favorites_title()}</h3>
    {#if list.length}
      <ol>
        {#each list as station, i (station.id)}
          <li>
            <span class="name">{station.name}</span>
            <Button
              variant="icon"
              icon="chevron-up"
              label={m.radio_move_up({ name: station.name })}
              disabled={i === 0}
              onclick={() => move(i, -1)}
            />
            <Button
              variant="icon"
              icon="chevron-down"
              label={m.radio_move_down({ name: station.name })}
              disabled={i === list.length - 1}
              onclick={() => move(i, 1)}
            />
            <Button
              variant="icon"
              icon="close"
              label={m.radio_unfavorite({ name: station.name })}
              onclick={() => setFavorite(station.id, false).finally(refresh)}
            />
          </li>
        {/each}
      </ol>
    {:else}
      <p class="empty">{m.radio_favorites_empty()}</p>
    {/if}
  </section>
  <PersonalStations />
</Dialog>

<style>
  h3 {
    margin: var(--space-4) 0 var(--space-2);
    font-size: var(--font-size-lg);
  }

  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .empty {
    color: var(--text-muted);
  }
</style>
