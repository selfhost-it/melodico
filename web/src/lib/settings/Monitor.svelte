<script lang="ts">
  import { m } from '../paraglide/messages';
  import CheckAgain from './CheckAgain.svelte';
  import ServiceCard from './ServiceCard.svelte';
  import { serviceCards } from './services';
  import type { connectionsQuery, Settings } from './settings';

  let {
    connections,
    settings
  }: { connections: ReturnType<typeof connectionsQuery>; settings: Settings } = $props();
  const id = $props.id();
  const cards = $derived(serviceCards(connections.data ?? [], settings));
</script>

<section aria-labelledby={id}>
  <header>
    <h2 {id}>{m.settings_connections()}</h2>
    <span>{m.settings_connections_hint()}</span>
  </header>
  <div class="cards" aria-live="polite" aria-busy={connections.isFetching}>
    {#each cards as card (card.id)}
      <ServiceCard {card} {connections} />
    {/each}
  </div>
  <CheckAgain {connections} />
</section>

<style>
  section {
    display: grid;
    gap: var(--space-6);
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2) var(--space-4);
  }
  span {
    font-size: var(--font-size-md);
    color: var(--text-subtle);
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(260px, 100%), 1fr));
    gap: var(--space-3);
  }
</style>
