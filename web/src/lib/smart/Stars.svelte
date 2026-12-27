<script lang="ts">
  import { m } from '../paraglide/messages';

  /** The rating of a track as five stars, read as "4 stelle" or "Senza voto". */
  let { rating }: { rating: number | null | undefined } = $props();
  const n = $derived(rating ?? 0);
</script>

<span class="stars" role="img" aria-label={n ? m.rating_stars({ count: n }) : m.smart_unrated()}>
  <span class="on">{'★'.repeat(n)}</span>{'★'.repeat(5 - n)}
</span>

<style>
  .stars {
    color: var(--icon-off);
    letter-spacing: 1px;
    cursor: auto;
  }

  .on {
    color: var(--accent);
  }
</style>
