<script lang="ts">
  import Button from '../components/Button.svelte';
  import { m } from '../paraglide/messages';
  import type { connectionsQuery } from './settings';

  let {
    connections,
    primary = false
  }: { connections: ReturnType<typeof connectionsQuery>; primary?: boolean } = $props();
</script>

<div>
  {#if connections.isError}
    <p role="alert">{m.settings_connections_failed()}</p>
  {/if}
  <!-- Keep keyboard focus while the check runs. -->
  <Button
    icon="refresh"
    variant={primary ? 'primary' : 'secondary'}
    aria-disabled={connections.isFetching}
    onclick={() => void (connections.isFetching || connections.refetch())}
  >
    {connections.isFetching ? m.settings_connections_checking() : m.settings_check_again()}
  </Button>
</div>

<style>
  p {
    color: var(--danger-text);
    margin: 0 0 var(--space-2);
  }
  div :global([aria-disabled='true']) {
    opacity: 0.6;
    cursor: progress;
  }
</style>
