<script lang="ts">
  import type { Snippet } from 'svelte';
  import { formatOf, genreOf, placeName, type Station } from './catalog';
  import StationArt from './StationArt.svelte';

  /** A station of a list: its logo, its name and "Boston · Jazz · AAC 128 kbps"; `actions` at the end. */
  let { station, actions }: { station: Station; actions?: Snippet } = $props();
  const details = $derived(
    [
      station.place ?? (station.countrycode ? placeName(station) : ''),
      genreOf(station),
      formatOf(station)
    ]
      .filter(Boolean)
      .join(' · ')
  );
</script>

<div class="row">
  <StationArt id={station.id} />
  <div class="text">
    <span class="name">{station.name}</span>
    <span class="details">{details}</span>
  </div>
  {@render actions?.()}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-lg);
  }

  .row:hover {
    background: var(--white-06);
  }

  .text {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  .name,
  .details {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name {
    font-weight: 600;
  }

  .details {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
</style>
