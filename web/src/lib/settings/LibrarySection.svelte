<script lang="ts">
  import { untrack } from 'svelte';
  import Button from '../components/Button.svelte';
  import ProgressBar from '../components/ProgressBar.svelte';
  import Switch from '../components/Switch.svelte';
  import { live } from '../api';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import { lastScan, scanView, scanWarnings, warningReason } from '../shell/scan';
  import { scanQuery } from '../shell/session';
  import ConfigNote from './ConfigNote.svelte';
  import Facts from './Facts.svelte';
  import { folderFact, watcherFacts } from './folders';
  import ScheduleField from './ScheduleField.svelte';
  import {
    saveSettings,
    startJob,
    validSchedule,
    type ServerAdminInfo,
    type Settings
  } from './settings';

  /**
   * "Libreria": the folders of melodico.toml read-only, "Scansiona ora", and the nightly scan, the file
   * watcher and the days before a missing track goes, saved together. Next to the switch, what the
   * watcher does now: the switch applies at the next start, and the watcher can fail to start.
   */
  let { settings, server }: { settings: Settings['library']; server: ServerAdminInfo } = $props();

  let scanTime = $state(untrack(() => settings.scan_time));
  let watch = $state(untrack(() => settings.watch));
  let missingDays = $state(untrack(() => String(settings.missing_days)));
  let busy = $state(false);

  // Share the scan status with the admin menu.
  const scan = scanQuery();
  const view = $derived(scanView(scan.data, live.jobs.scan));

  const folders = $derived([
    folderFact(m.settings_music_dir(), server.music_dir),
    folderFact(m.settings_audiobooks_dir(), server.audiobooks_dir)
  ]);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !validSchedule(event)) return;
    busy = true;
    const saved = await saveSettings({
      library: { scan_time: scanTime, watch, missing_days: Number(missingDays) }
    });
    if (!saved) {
      scanTime = settings.scan_time;
      watch = settings.watch;
      missingDays = String(settings.missing_days);
    }
    busy = false;
  }
</script>

<Section title={m.settings_library()}>
  <Facts items={folders} />
  <ConfigNote />
  <div class="scan">
    <div>
      <Button
        icon="refresh"
        disabled={view.running}
        onclick={() => startJob('/api/library/scan', m.settings_scan_started())}
      >
        {m.settings_scan_now()}
      </Button>
    </div>
    {#if view.running}
      <p class="line num">
        {m.settings_scanning({ percent: view.percent })}
      </p>
      <ProgressBar value={view.percent} label={m.scan_progress()} />
    {/if}
    {#if scan.data}
      <p class="last">{lastScan(scan.data)}</p>
      {#each scanWarnings(scan.data, false) as warning (warning.library)}
        <p class="line">{warningReason(warning)}</p>
      {/each}
    {/if}
  </div>
  <form novalidate onsubmit={save}>
    <ScheduleField type="time" label={m.settings_scan_time()} bind:value={scanTime} />
    <Switch label={m.settings_watch()} description={m.settings_watch_hint()} bind:checked={watch} />
    <Facts items={watcherFacts(server.watcher)} />
    <ScheduleField
      type="number"
      label={m.settings_missing_days()}
      bind:value={missingDays}
      min={0}
      max={3650}
    />
    <p class="last">{m.settings_missing_hint()}</p>
    <div><Button type="submit" variant="primary" disabled={busy}>{m.settings_save()}</Button></div>
  </form>
</Section>

<style>
  .scan {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    max-width: 28rem;
  }

  .line {
    margin: 0;
    color: var(--text-2);
    font-size: var(--font-size-sm);
  }

  .scan :global(.fill) {
    transition: none;
  }

  .last {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    max-width: 28rem;
  }
</style>
