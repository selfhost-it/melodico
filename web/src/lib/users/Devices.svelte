<script lang="ts">
  import { api } from '../api';
  import Button from '../components/Button.svelte';
  import { focusRow } from '../components/focus';
  import Icon from '../components/Icon.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import RevokeKey from '../profile/RevokeKey.svelte';
  import { deviceMeta, deviceWhen } from './labels';
  import { devicesQuery, failed, refresh, type Device } from './users';

  /**
   * "Dispositivi connessi" of a user: its browsers and the keys of its apps, each with a
   * button that disconnects it (a key asks first), and "Disconnetti da tutti".
   */
  let { id, name }: { id: number; name: string } = $props();

  const devices = devicesQuery(() => id);
  const list = $derived(devices.data ?? []);
  let section = $state<HTMLElement>();

  async function end(device: Device, row: number) {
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
    await focusRow(section, row);
  }

  async function endAll() {
    try {
      await api.POST('/api/admin/users/{id}/logout-all', { params: { path: { id } } });
      toast(m.users_logout_all_done({ name }));
    } catch (error) {
      failed(error, m.users_failed());
    }
    await refresh();
    // The button leaves with the last row.
    await focusRow(section, 0);
  }
</script>

<section bind:this={section} aria-labelledby="devices-title">
  <h3 id="devices-title">{m.users_devices()}</h3>
  {#if devices.isSuccess && list.length === 0}
    <p class="muted">{m.users_no_devices()}</p>
  {:else}
    <ul>
      {#each list as device, row (`${device.kind}-${device.id}`)}
        {@const label = device.device ?? m.session_unknown()}
        {@const action = m.session_revoke_named({ device: label })}
        <li>
          <span class="icon"><Icon name={device.mobile ? 'phone' : 'desktop'} size={18} /></span>
          <span class="text">
            <span class="name">{label}</span>
            <span class="meta">{deviceMeta(device)}</span>
          </span>
          <span class="when">{deviceWhen(device)}</span>
          {#if device.kind === 'session'}
            <Button label={action} onclick={() => end(device, row)}>{m.session_revoke()}</Button>
          {:else}
            <RevokeKey name={label} label={action} onrevoke={() => end(device, row)}>
              {m.session_revoke()}
            </RevokeKey>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if list.length > 0}
    <Button variant="ghost" onclick={endAll}>{m.users_logout_all()}</Button>
  {/if}
</section>

<style>
  ul {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 10px 12px;
    border-radius: var(--radius-xl);
    background: var(--white-04);
    flex-wrap: wrap;
  }

  .icon {
    display: grid;
    place-items: center;
    color: var(--text-muted);
  }

  section :global(.btn) {
    font-size: var(--font-size-md);
    padding-inline: 10px;
    max-width: 100%;
    white-space: normal;
  }

  .text {
    display: flex;
    flex: 1 1 100px;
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
