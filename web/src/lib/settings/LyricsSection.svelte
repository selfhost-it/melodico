<script lang="ts">
  import Button from '../components/Button.svelte';
  import Select from '../components/Select.svelte';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import { serverQuery } from '../shell/session';
  import { saveSettings, type Settings } from './settings';

  let { settings }: { settings: Settings['lyrics'] } = $props();
  const server = serverQuery();
  const external = $derived(server.data?.admin?.lyrics_dir);
  const modes = $derived([
    { value: 'off', label: m.settings_lyrics_off() },
    { value: 'on_demand', label: m.settings_lyrics_on_demand() },
    { value: 'automatic', label: m.settings_lyrics_automatic() }
  ]);
  const destinations = $derived([
    { value: 'data', label: m.settings_lyrics_data() },
    { value: 'album', label: m.settings_lyrics_album() },
    ...(external ? [{ value: 'external', label: m.settings_lyrics_external() }] : [])
  ]);
  let mode = $derived(settings.mode);
  const savedStorage = $derived(
    settings.storage === 'external' && !external ? 'data' : settings.storage
  );
  let storage = $derived(savedStorage);
  let busy = $state(false);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    if (!(await saveSettings({ lyrics: { mode, storage } }))) {
      mode = settings.mode;
      storage = savedStorage;
    }
    busy = false;
  }
</script>

<Section title={m.settings_lyrics_title()}>
  <p>{m.settings_lyrics_intro()}</p>
  <form onsubmit={save}>
    <div class="choices">
      <Select label={m.settings_lyrics_mode()} items={modes} bind:value={mode} />
      <Select label={m.settings_lyrics_storage()} items={destinations} bind:value={storage} />
    </div>
    <p>{m.settings_lyrics_notice()}</p>
    {#if storage === 'album'}
      <p>{m.settings_lyrics_album_notice()}</p>
    {:else if storage === 'external' && external}
      <p>{m.settings_lyrics_external_notice({ path: external })}</p>
    {/if}
    {#if !external}
      <p>{m.settings_lyrics_config()}</p>
    {/if}
    <div><Button type="submit" variant="primary" disabled={busy}>{m.settings_save()}</Button></div>
  </form>
</Section>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
  }

  .choices :global(.select) {
    max-width: 100%;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  p {
    margin: 0;
    max-width: 80ch;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
</style>
