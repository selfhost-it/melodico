<script lang="ts">
  import { providerNames } from '../ai/ai';
  import Button from '../components/Button.svelte';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import ConnectionStatus from './ConnectionStatus.svelte';
  import { connectionsQuery } from './settings';

  /**
   * "Connessioni": each service that needs a credential, checked when the page opens and with
   * "Verifica di nuovo", never at intervals. No field takes a credential: they live in the
   * environment of the server.
   */
  const connections = connectionsQuery();
  const names: Record<string, string> = providerNames;
  const label = (name: string) =>
    name === 'oidc' ? m.settings_connection_oidc() : (names[name] ?? name);
</script>

<Section title={m.settings_connections()}>
  <p class="muted">{m.settings_connections_hint()}</p>
  <div aria-live="polite" aria-busy={connections.isFetching}>
    <!-- A check again keeps the list in place: only the first check has nothing to show. -->
    {#if connections.isPending}
      <p class="muted">{m.settings_connections_checking()}</p>
    {:else if connections.data}
      <ul>
        {#each connections.data as connection (connection.name)}
          <li>
            <ConnectionStatus
              label={label(connection.name)}
              state={connection.state}
              variables={connection.variables}
              optional={connection.optional_variables}
              message={connection.message ?? null}
            />
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted">{m.settings_connections_failed()}</p>
    {/if}
  </div>
  <div>
    <!-- aria-disabled, not disabled: a disabled button drops the focus to the page. -->
    <Button
      icon="refresh"
      class={connections.isFetching ? 'busy' : undefined}
      aria-disabled={connections.isFetching}
      onclick={() => void (connections.isFetching || connections.refetch())}
    >
      {connections.isFetching ? m.settings_connections_checking() : m.settings_check_again()}
    </Button>
  </div>
</Section>

<style>
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  p {
    margin: 0;
  }

  .muted {
    color: var(--text-muted);
  }

  div :global(.busy) {
    opacity: 0.6;
    cursor: progress;
  }
</style>
