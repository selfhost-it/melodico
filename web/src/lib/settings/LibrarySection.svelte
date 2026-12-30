<script lang="ts">
  import { untrack } from 'svelte';
  import Button from '../components/Button.svelte';
  import Switch from '../components/Switch.svelte';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import ConfigNote from './ConfigNote.svelte';
  import Facts from './Facts.svelte';
  import { folderFact, watcherFacts } from './folders';
  import ScheduleField from './ScheduleField.svelte';
  import { saveSettings, validSchedule, type ServerAdminInfo, type Settings } from './settings';

  /**
   * "Libreria": the folders of melodico.toml read-only and the nightly scan, the file
   * watcher and the days before a missing track goes, saved together. Next to the switch, what the
   * watcher does now: the switch applies at the next start, and the watcher can fail to start.
   */
  let { settings, server }: { settings: Settings['library']; server: ServerAdminInfo } = $props();

  let scanTime = $state(untrack(() => settings.scan_time));
  let watch = $state(untrack(() => settings.watch));
  let missingDays = $state(untrack(() => String(settings.missing_days)));
  let busy = $state(false);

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

<Section title={m.settings_library()} icon="album">
  <Facts items={folders} />
  <ConfigNote />
  <form novalidate onsubmit={save}>
    <ScheduleField type="time" label={m.settings_scan_time()} bind:value={scanTime} />
    <div class="watch">
      <Switch label={m.settings_watch()} description={m.settings_watch_hint()} bind:checked={watch}>
        {#snippet note()}
          {#each watcherFacts(server.watcher) as fact (fact.label)}
            <span>{fact.label}</span> · <strong>{fact.value}</strong>
          {/each}
        {/snippet}
      </Switch>
    </div>
    <ScheduleField
      type="number"
      label={m.settings_missing_days()}
      hint={m.settings_missing_hint()}
      bind:value={missingDays}
      min={0}
      max={3650}
    />
    <div class="save">
      <Button type="submit" variant="primary" disabled={busy}>{m.settings_save()}</Button>
    </div>
  </form>
</Section>

<style>
  .watch,
  .save {
    border-top: 1px solid var(--white-07);
    padding-top: 10px;
  }
  .watch {
    padding-bottom: 10px;
  }
  .watch :global(.row) {
    min-height: 48px;
  }
</style>
