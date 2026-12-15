<script lang="ts">
  import { api } from '../api';
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { deviceMeta, deviceWhen } from './labels';
  import Panel from './Panel.svelte';
  import { devicesQuery, failed, refresh, type Device } from './users';

  /**
   * "Dispositivi connessi" of a user: its browsers and the keys of its apps, each with a
   * button that disconnects it, and "Disconnetti da tutti".
   */
  let { id, name }: { id: number; name: string } = $props();

  const devices = devicesQuery(() => id);
  const list = $derived(devices.data ?? []);

  async function end(device: Device) {
    try {
      if (device.kind === 'session') {
        await api.DELETE('/api/admin/users/{id}/sessions/{session}', {
          params: { path: { id, session: device.id } }
        });
      } else {
        await api.DELETE('/api/admin/users/{id}/app-keys/{key}', {
          params: { path: { id, key: device.id } }
        });
      }
      toast(m.session_revoked({ device: device.device ?? m.session_unknown() }));
    } catch (error) {
      failed(error, m.users_failed());
    }
    await refresh();
  }

  async function endAll() {
    try {
      await api.POST('/api/admin/users/{id}/logout-all', { params: { path: { id } } });
      toast(m.users_logout_all_done({ name }));
    } catch (error) {
      failed(error, m.users_failed());
    }
    await refresh();
  }
</script>

<Panel title={m.users_devices()}>
  {#snippet aside()}
    {#if list.length > 0}
      <Button variant="ghost" onclick={endAll}>{m.users_logout_all()}</Button>
    {/if}
  {/snippet}
  {#if devices.isSuccess && list.length === 0}
    <p class="muted">{m.users_no_devices()}</p>
  {:else}
    <ul>
      {#each list as device (`${device.kind}-${device.id}`)}
        {@const label = device.device ?? m.session_unknown()}
        <li>
          <span class="icon"><Icon name={device.mobile ? 'phone' : 'desktop'} size={18} /></span>
          <span class="text">
            <span class="name">{label}</span>
            <span class="meta">{deviceMeta(device)}</span>
          </span>
          <span class="when">{deviceWhen(device)}</span>
          <Button label={m.session_revoke_named({ device: label })} onclick={() => end(device)}>
            {m.session_revoke()}
          </Button>
        </li>
      {/each}
    </ul>
  {/if}
</Panel>

<style>
  ul {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 10px 0;
    border-top: 1px solid var(--white-06);
  }

  .icon {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-lg);
    background: var(--white-05);
    color: var(--text-muted);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    font-weight: 600;
  }

  .meta,
  .when,
  .muted {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  .muted {
    margin: 0;
  }
</style>
