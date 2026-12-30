<script lang="ts">
  import FoldersCard from '../folders/FoldersCard.svelte';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import { meQuery } from '../shell/session';
  import PageState from '../shell/PageState.svelte';
  import HealthSummary from './health/HealthSummary.svelte';
  import ScanActions from './health/ScanActions.svelte';
  import { adminServerQuery } from './settings';
  import AccessProblems from './storage/AccessProblems.svelte';
  import { issueScope } from './storage/issues';
  import type { AccessChecks } from './storage/access.svelte';

  let { access }: { access: AccessChecks } = $props();
  const me = meQuery();
  const server = adminServerQuery(() => me.data?.role === 'admin');
</script>

<PageState loading={server.isPending} error={server.isError} onretry={() => server.refetch()}>
  {#if server.data?.admin}
    <div class="panels">
      {#if me.isSuccess && me.data.libraries.includes('music')}
        <HealthSummary access={server.data.admin.music_dir ? access : undefined} />
      {:else}
        <Section title={m.settings_library()} icon="album">
          {#snippet tools()}<ScanActions />{/snippet}
        </Section>
      {/if}
      {#key issueScope(me.data)}
        <AccessProblems {access} server={server.data.admin} />
      {/key}
      <FoldersCard server={server.data.admin} />
    </div>
  {/if}
</PageState>

<style>
  .panels {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-6);
    max-width: 1180px;
  }
</style>
