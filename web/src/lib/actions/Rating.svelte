<script lang="ts">
  import StarRating from '../components/StarRating.svelte';
  import { m } from '../paraglide/messages';
  import { meQuery } from '../shell/session';
  import { can } from './actions';
  import { rate, shown, type Kind } from './userdata.svelte';

  /**
   * "Il tuo voto" of a track, album, artist or audiobook: saved at once, back on a refusal. A listener does
   * not see it. `label` names the group (by default "Voto per {title}").
   */
  let {
    kind,
    id,
    title,
    rating,
    label,
    size = 22
  }: {
    kind: Kind;
    id: number;
    title: string;
    rating: number | null | undefined;
    label?: string;
    size?: number;
  } = $props();

  const me = meQuery();
</script>

{#if can(me.data).contribute}
  <StarRating
    value={shown(kind, id, 'rating', rating ?? null) ?? 0}
    label={label ?? m.action_rating_for({ title })}
    starLabel={(count) => m.rating_stars({ count })}
    {size}
    onchange={(value) => void rate(kind, id, value || null)}
  />
{/if}
