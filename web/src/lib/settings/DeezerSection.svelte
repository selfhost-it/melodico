<script lang="ts">
  import Switch from '../components/Switch.svelte';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import { saveSettings, type Settings } from './settings';

  /** "Deezer": the switch "Deezer attivo", saved at once, and the notice of non-affiliation. */
  let { settings }: { settings: Settings['deezer'] } = $props();
</script>

<Section title={m.settings_deezer()}>
  <Switch
    label={m.settings_deezer_enabled()}
    description={m.settings_deezer_notice()}
    bind:checked={() => settings.enabled, (enabled) => void saveSettings({ deezer: { enabled } })}
  />
</Section>
