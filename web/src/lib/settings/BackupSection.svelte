<script lang="ts">
  import { untrack } from 'svelte';
  import { live } from '../api';
  import Button from '../components/Button.svelte';
  import { formatDayTime } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import RestoreSection from './RestoreSection.svelte';
  import ScheduleField from './ScheduleField.svelte';
  import {
    fromSeconds,
    saveSettings,
    startJob,
    validSchedule,
    type ServerAdminInfo,
    type Settings
  } from './settings';

  /**
   * "Backup": the time of the nightly snapshot and the copies kept, the last backup, a backup now and
   * the export of the data, which downloads once it has ended.
   */
  let {
    settings,
    server,
    onrestored
  }: { settings: Settings['backup']; server: ServerAdminInfo; onrestored: () => void } = $props();

  let time = $state(untrack(() => settings.time));
  let keep = $state(untrack(() => String(settings.keep)));
  let busy = $state(false);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !validSchedule(event)) return;
    busy = true;
    const saved = await saveSettings({ backup: { time, keep: Number(keep) } });
    if (!saved) {
      time = settings.time;
      keep = String(settings.keep);
    }
    busy = false;
  }
</script>

<Section title={m.settings_backup()} icon="restore">
  <div class="action">
    <div role="status" aria-label={m.settings_backup_status()}>
      {server.last_backup
        ? m.settings_last_backup({ when: formatDayTime(fromSeconds(server.last_backup)) })
        : m.settings_no_backup()}
    </div>

    <Button
      disabled={!!live.jobs.backup}
      onclick={() => startJob('/api/admin/backup', m.settings_backup_started())}
    >
      {m.settings_backup_now()}
    </Button>
  </div>
  <div class="action">
    {#if server.last_export}
      <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- a download from the API, not a page -->
      <a href="/api/admin/export" download>
        {m.settings_export_download({ when: formatDayTime(fromSeconds(server.last_export)) })}
      </a>
    {:else}<span>{m.settings_no_export()}</span>{/if}
    <Button
      disabled={!!live.jobs.export}
      onclick={() => startJob('/api/admin/export', m.settings_export_started())}
    >
      {m.settings_export()}
    </Button>
  </div>
  <form novalidate onsubmit={save}>
    <ScheduleField type="time" label={m.settings_backup_time()} bind:value={time} />
    <ScheduleField
      type="number"
      label={m.settings_backup_keep()}
      bind:value={keep}
      min={1}
      max={365}
    />
    <div class="save">
      <Button type="submit" variant="primary" disabled={busy}>{m.settings_save()}</Button>
    </div>
  </form>

  <RestoreSection {server} {onrestored} />
</Section>

<style>
  .action {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px var(--space-4);
    min-height: 48px;
    padding-bottom: 10px;
    margin-bottom: calc(-1 * var(--space-4));
  }
  .action + .action,
  .save {
    padding-top: 10px;
    border-top: 1px solid var(--white-07);
  }
  .save {
    padding-bottom: var(--space-4);
    border-bottom: 1px solid var(--white-12);
  }
  a {
    color: var(--accent);
    font-weight: 600;
  }
</style>
