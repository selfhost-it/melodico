<script lang="ts">
  import FavoriteHeart from '../components/FavoriteHeart.svelte';
  import { m } from '../paraglide/messages';
  import { meQuery } from '../shell/session';
  import { can } from './actions';
  import { setFavorite, shown, type Kind } from './userdata.svelte';

  /** "Aggiungi ai preferiti" / "Togli dai preferiti": saved at once, back on a refusal. A listener does not see it. */
  let {
    kind,
    id,
    title,
    favorite,
    tabindex
  }: { kind: Kind; id: number; title: string; favorite: boolean; tabindex?: number } = $props();

  const me = meQuery();
  const pressed = $derived(shown(kind, id, 'favorite', favorite));
</script>

{#if can(me.data).contribute}
  <FavoriteHeart
    {pressed}
    {tabindex}
    label={pressed ? m.action_favorite_remove({ title }) : m.action_favorite_add({ title })}
    onchange={(on) => void setFavorite(kind, id, on)}
  />
{/if}
