<script lang="ts">
  import FoldersCard from '../folders/FoldersCard.svelte';
  import { meQuery } from '../shell/session';
  import PageState from '../shell/PageState.svelte';
  import BackupSection from './BackupSection.svelte';
  import HealthSummary from './health/HealthSummary.svelte';
  import LibrarySection from './LibrarySection.svelte';
  import { adminServerQuery, settingsQuery } from './settings';

  const me = meQuery();
  const admin = () => me.data?.role === 'admin';
  const settings = settingsQuery(admin);
  const server = adminServerQuery(admin);
  // Both forms keep local edits across refetches. Discard them after replacing the database.
  let restores = $state(0);
  const queries = [settings, server];
  const loading = $derived(queries.map((query) => query.isPending).some(Boolean));
  const failed = $derived(queries.map((query) => query.isError).some(Boolean));
</script>

<PageState
  {loading}
  error={failed}
  onretry={() => Promise.all(queries.map((query) => query.refetch()))}
>
  {#if settings.data && server.data?.admin}
    <div class="panels">
      {#key restores}
        <LibrarySection settings={settings.data.library} server={server.data.admin} />
        <BackupSection
          settings={settings.data.backup}
          server={server.data.admin}
          onrestored={() => restores++}
        />
      {/key}
      {#if me.isSuccess && me.data.libraries.includes('music')}
        <HealthSummary />
      {/if}
      <FoldersCard server={server.data.admin} />
    </div>
  {/if}
</PageState>

<style>
  .panels {
    display: grid;
    gap: var(--space-6);
    grid-template-columns: repeat(auto-fit, minmax(min(420px, 100%), 1fr));
    max-width: 1180px;
  }
</style>
