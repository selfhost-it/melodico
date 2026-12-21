<script lang="ts">
  import Switch from '../components/Switch.svelte';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import { saveSettings, type Settings } from './settings';

  let { settings }: { settings: Pick<Settings, 'deezer' | 'openlibrary'> } = $props();
</script>

<Section title={m.settings_deezer()}>
  <Switch
    label={m.settings_deezer_enabled()}
    description={m.metadata_deezer()}
    bind:checked={
      () => settings.deezer.enabled, (enabled) => void saveSettings({ deezer: { enabled } })
    }
  />
</Section>

<Section title={m.settings_openlibrary()}>
  <Switch
    label={m.settings_openlibrary_enabled()}
    description={m.settings_openlibrary_notice()}
    bind:checked={
      () => settings.openlibrary.enabled,
      (enabled) => void saveSettings({ openlibrary: { enabled } })
    }
  />
</Section>
