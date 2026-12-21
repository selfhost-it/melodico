<script lang="ts">
  import { m } from '../paraglide/messages';
  import Account from '../profile/Account.svelte';
  import AppKeys from '../profile/AppKeys.svelte';
  import Appearance from '../profile/Appearance.svelte';
  import Audiobooks from '../profile/Audiobooks.svelte';
  import History from '../profile/History.svelte';
  import Playback from '../profile/Playback.svelte';
  import Section from '../profile/Section.svelte';
  import Sessions from '../profile/Sessions.svelte';
  import PageState from '../shell/PageState.svelte';
  import { meQuery, prefsQuery, serverQuery } from '../shell/session';

  const me = meQuery();
  const prefs = prefsQuery();
  const server = serverQuery();
  // Where the apps reach melodico: public_url, else the address of this page.
  const address = $derived(server.data?.public_url ?? location.origin);
</script>

<PageState loading={prefs.isPending} error={prefs.isError} onretry={() => prefs.refetch()}>
  <div class="panels">
    {#if me.data && prefs.data}
      <Account me={me.data} />
      <Appearance prefs={prefs.data} />
      <Playback prefs={prefs.data} maximum={me.data.max_quality} />
      {#if me.data.libraries.includes('audiobooks')}
        <Audiobooks prefs={prefs.data} />
      {/if}
      <Sessions />
      {#if me.data.permissions.includes('app_access')}
        <AppKeys username={me.data.username} {address} />
      {:else}
        <Section title={m.keys_title()}><p>{m.keys_forbidden()}</p></Section>
      {/if}
      <History prefs={prefs.data} />
    {/if}
  </div>
</PageState>

<style>
  .panels {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(420px, 100%), 1fr));
    gap: var(--space-6);
    max-width: 1180px;
  }

  p {
    margin: 0;
    color: var(--text-muted);
  }
</style>
