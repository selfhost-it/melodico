<script lang="ts">
  import { m } from '../../../lib/paraglide/messages';
  import Account from '../../../lib/profile/Account.svelte';
  import AppKeys from '../../../lib/profile/AppKeys.svelte';
  import Preferences from '../../../lib/profile/Preferences.svelte';
  import Section from '../../../lib/profile/Section.svelte';
  import Sessions from '../../../lib/profile/Sessions.svelte';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery, prefsQuery, serverQuery } from '../../../lib/shell/session';

  /**
   * The profile: preferences, account, sessions and the keys of the apps. In the
   * style of the Users page.
   */
  const me = meQuery();
  const prefs = prefsQuery();
  const server = serverQuery();
  // Where the apps reach melodico: public_url, else the address of this page.
  const address = $derived(server.data?.public_url ?? location.origin);
</script>

<Page title={m.user_profile()}>
  <PageState loading={prefs.isPending} error={prefs.isError} onretry={() => prefs.refetch()}>
    <div class="panels">
      {#if prefs.data}<Preferences prefs={prefs.data} />{/if}
      {#if me.data}
        <Account me={me.data} />
        <Sessions />
        {#if me.data.permissions.includes('app_access')}
          <AppKeys username={me.data.username} {address} />
        {:else}
          <Section title={m.keys_title()}><p>{m.keys_forbidden()}</p></Section>
        {/if}
      {/if}
    </div>
  </PageState>
</Page>

<style>
  .panels {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    max-width: 52rem;
  }

  p {
    margin: 0;
    color: var(--text-muted);
  }
</style>
