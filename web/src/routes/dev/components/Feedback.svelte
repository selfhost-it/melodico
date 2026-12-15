<script lang="ts">
  import Button from '../../../lib/components/Button.svelte';
  import EmptyState from '../../../lib/components/EmptyState.svelte';
  import ProgressBar from '../../../lib/components/ProgressBar.svelte';
  import Skeleton from '../../../lib/components/Skeleton.svelte';
</script>

<section aria-labelledby="feedback">
  <h2 id="feedback">Loading and empty states</h2>
  <div class="row" aria-busy="true">
    <Skeleton width="148px" height="148px" radius="var(--radius-xl)" />
    <div class="lines">
      <Skeleton width="180px" />
      <Skeleton width="120px" />
    </div>
  </div>
  <div class="scan">
    <p class="num">Scanning <span>42%</span></p>
    <ProgressBar value={42} label="Library scan" />
  </div>
  <EmptyState
    icon="album"
    title="No albums yet"
    description="Add a music folder in the settings, then scan the library."
  >
    {#snippet action()}<Button variant="primary" icon="refresh">Scan now</Button>{/snippet}
  </EmptyState>
</section>

<style>
  .lines {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .scan {
    max-width: 280px;
  }

  .scan p {
    display: flex;
    justify-content: space-between;
    margin: 0 0 6px;
    color: var(--text-2);
    font-size: var(--font-size-sm);
  }
</style>
