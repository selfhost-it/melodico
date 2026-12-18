<script lang="ts">
  import { resolve } from '$app/paths';
  import Icon from '../../../../lib/components/Icon.svelte';
  import { m } from '../../../../lib/paraglide/messages';
  import AiSection from '../../../../lib/settings/AiSection.svelte';
  import BackupSection from '../../../../lib/settings/BackupSection.svelte';
  import ConnectionsSection from '../../../../lib/settings/ConnectionsSection.svelte';
  import DeezerSection from '../../../../lib/settings/DeezerSection.svelte';
  import LibrarySection from '../../../../lib/settings/LibrarySection.svelte';
  import ServerSection from '../../../../lib/settings/ServerSection.svelte';
  import {
    adminServerQuery,
    dataUsedQuery,
    settingsQuery
  } from '../../../../lib/settings/settings';
  import Page from '../../../../lib/shell/Page.svelte';
  import PageState from '../../../../lib/shell/PageState.svelte';
  import { meQuery, signOut } from '../../../../lib/shell/session';

  /**
   * The settings of the server, for admins: in the style of the Users page. The
   * values of melodico.toml show read-only (docs/settings.md). The radio adds its section.
   */
  const switchHint = $props.id();
  const me = meQuery();
  const admin = $derived(me.data?.role === 'admin');
  const settings = settingsQuery(() => admin);
  const server = adminServerQuery(() => admin);
  const dataUsed = dataUsedQuery(() => admin);
  // The queries are all read every time: a read skipped by `||` left the page loading for good, as the
  // query not read stopped telling its changes (seen when one answer came later than the other).
  const queries = [settings, server, dataUsed];
  const loading = $derived(queries.map((query) => query.isPending).some(Boolean));
  const failed = $derived(queries.map((query) => query.isError).some(Boolean));
</script>

<Page title={m.nav_settings()}>
  {#if me.data && !admin}
    <p class="muted">{m.settings_admin_only()}</p>
  {:else}
    {#if admin}
      <div class="accounts">
        <a class="btn btn-secondary" href={resolve('/(app)/users')}>
          <Icon name="users" size={18} />{m.page_users()}
        </a>
        <button
          type="button"
          class="btn btn-secondary"
          aria-describedby={switchHint}
          onclick={signOut}
        >
          <Icon name="sign-out" size={18} />{m.settings_switch_user()}
        </button>
        <p id={switchHint} class="muted">{m.settings_switch_hint()}</p>
      </div>
    {/if}
    <PageState
      {loading}
      error={failed}
      onretry={() => Promise.all(queries.map((query) => query.refetch()))}
    >
      {#if settings.data && server.data?.admin}
        <div class="panels">
          <LibrarySection settings={settings.data.library} server={server.data.admin} />
          <BackupSection settings={settings.data.backup} server={server.data.admin} />
          <ServerSection info={server.data} used={dataUsed.data ?? null} />
          <DeezerSection settings={settings.data.deezer} />
          <AiSection limits={settings.data.ai} />
          <ConnectionsSection />
        </div>
      {/if}
    </PageState>
  {/if}
</Page>

<style>
  .accounts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    margin-bottom: var(--space-6);
  }

  .accounts a {
    text-decoration: none;
  }

  .accounts button {
    white-space: normal;
  }

  .accounts p {
    flex-basis: 100%;
    font-size: var(--font-size-sm);
  }

  .panels {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    max-width: 52rem;
  }

  .muted {
    margin: 0;
    color: var(--text-muted);
  }
</style>
