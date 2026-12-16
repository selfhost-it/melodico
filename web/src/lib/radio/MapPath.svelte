<script lang="ts">
  import { m } from '../paraglide/messages';
  import { continentName, placeName, type Spot } from './catalog';

  /** Where the map is: the world, a continent, a place. Each step but the last goes back to it. */
  let { spot = $bindable() }: { spot: Spot } = $props();
</script>

<nav class="crumbs" aria-label={m.radio_crumbs()}>
  <ol>
    <li>
      {#if spot.continent}
        <button type="button" class="crumb" onclick={() => (spot = {})}>{m.radio_world()}</button>
      {:else}<span aria-current="location">{m.radio_world()}</span>{/if}
    </li>
    {#if spot.continent}
      <li>
        {#if spot.place}
          <button
            type="button"
            class="crumb"
            onclick={() => (spot = { continent: spot.continent })}
          >
            {continentName(spot.continent)}
          </button>
        {:else}<span aria-current="location">{continentName(spot.continent)}</span>{/if}
      </li>
    {/if}
    {#if spot.place}<li><span aria-current="location">{placeName(spot.place)}</span></li>{/if}
  </ol>
</nav>

<style>
  .crumbs ol {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: 0 0 var(--space-3);
    padding: 0;
    list-style: none;
    color: var(--text-muted);
  }

  .crumbs li + li::before {
    content: '/';
    margin-right: var(--space-2);
    color: var(--text-subtle);
  }

  .crumbs [aria-current] {
    color: var(--text);
    font-weight: 600;
  }

  .crumb {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .crumb:hover {
    color: var(--text);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
</style>
