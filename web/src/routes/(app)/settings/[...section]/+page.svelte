<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import HealthPage from '../../../../lib/settings/health/HealthPage.svelte';
  import LibraryTab from '../../../../lib/settings/LibraryTab.svelte';
  import PrefsTab from '../../../../lib/settings/PrefsTab.svelte';
  import ServicesTab from '../../../../lib/settings/ServicesTab.svelte';
  import SettingsHeader from '../../../../lib/settings/SettingsHeader.svelte';
  import SettingsTabs from '../../../../lib/settings/SettingsTabs.svelte';
  import UsersTab from '../../../../lib/settings/UsersTab.svelte';
  import { connectionsQuery } from '../../../../lib/settings/settings';
  import { settingsRoute } from '../../../../lib/settings/tabs';
  import { meQuery } from '../../../../lib/shell/session';
  import { usersQuery } from '../../../../lib/users/users';

  const me = meQuery();
  const admin = $derived(me.data?.role === 'admin');
  const music = $derived(me.isSuccess && me.data.libraries.includes('music'));
  const route = $derived(settingsRoute(page.params.section ?? '', admin, music));
  // These two results also feed the badges. Keep a single observer across tab changes.
  const list = usersQuery(() => admin);
  const connections = connectionsQuery(() => admin);

  $effect(() => {
    if (me.data && route.redirect) {
      // eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved in settingsRoute
      void goto(route.redirect, { replace: true });
    }
  });
</script>

<SettingsHeader {admin}>
  {#if admin}
    <SettingsTabs
      tab={route.tab}
      count={list.data?.users.length}
      warning={connections.data?.some((item) => item.state === 'error') ?? false}
    >
      {#if route.tab === 'preferences'}
        <PrefsTab />
      {:else if route.health}
        <HealthPage />
      {:else if route.tab === 'library'}
        <LibraryTab />
      {:else if route.tab === 'users'}
        <UsersTab {list} {connections} />
      {:else}
        <ServicesTab {connections} />
      {/if}
    </SettingsTabs>
  {:else}
    <div class="divider"></div>
    <PrefsTab />
  {/if}
</SettingsHeader>

<style>
  .divider {
    border-bottom: 1px solid var(--white-12);
    margin-bottom: 28px;
  }
</style>
