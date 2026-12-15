<script lang="ts">
  import { untrack } from 'svelte';
  import { live } from '../api';
  import Button from '../components/Button.svelte';
  import TextField from '../components/TextField.svelte';
  import { formatDayTime } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import {
    fromSeconds,
    saveSettings,
    startJob,
    type ServerAdminInfo,
    type Settings
  } from './settings';

  /**
   * "Backup": the time of the nightly snapshot and the copies kept, the last backup, a backup now and
   * the export of the data, which downloads once it has ended.
   */
  let { settings, server }: { settings: Settings['backup']; server: ServerAdminInfo } = $props();

  let time = $state(untrack(() => settings.time));
  let keep = $state(untrack(() => String(settings.keep)));
  let busy = $state(false);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    await saveSettings({ backup: { time, keep: Number(keep) } });
    busy = false;
  }
</script>

<Section title={m.settings_backup()}>
  <p>
    {server.last_backup
      ? m.settings_last_backup({ when: formatDayTime(fromSeconds(server.last_backup)) })
      : m.settings_no_backup()}
  </p>
  <div class="actions">
    <Button
      disabled={!!live.jobs.backup}
      onclick={() => startJob('/api/admin/backup', m.settings_backup_started())}
    >
      {m.settings_backup_now()}
    </Button>
    <Button
      disabled={!!live.jobs.export}
      onclick={() => startJob('/api/admin/export', m.settings_export_started())}
    >
      {m.settings_export()}
    </Button>
    {#if server.last_export}
      <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- a download from the API, not a page -->
      <a href="/api/admin/export" download>
        {m.settings_export_download({ when: formatDayTime(fromSeconds(server.last_export)) })}
      </a>
    {/if}
  </div>
  <form onsubmit={save}>
    <TextField type="time" label={m.settings_backup_time()} bind:value={time} required />
    <TextField
      type="number"
      label={m.settings_backup_keep()}
      bind:value={keep}
      min={1}
      max={365}
      step={1}
      required
    />
    <div><Button type="submit" variant="primary" disabled={busy}>{m.save()}</Button></div>
  </form>
</Section>

<style>
  p {
    margin: 0;
    color: var(--text-muted);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
  }

  a {
    color: var(--accent);
    font-weight: 600;
  }

  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    max-width: 28rem;
  }
</style>
