<script lang="ts">
  import { formatBytes } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import type { components } from '../api/schema';
  import ConfigNote from './ConfigNote.svelte';
  import Facts from './Facts.svelte';
  import { folderFact } from './folders';

  /** "Server": the version and what melodico.toml sets, read-only, with the space the data takes. */
  let { info, used }: { info: components['schemas']['ServerInfo']; used: number | null } = $props();

  const items = $derived.by(() => {
    const admin = info.admin;
    return [
      { label: m.settings_version(), value: info.version },
      { label: m.settings_public_url(), value: info.public_url ?? m.settings_not_set() },
      {
        label: m.settings_https(),
        value: info.secure_context ? m.settings_yes() : m.settings_no()
      },
      {
        label: m.settings_ffmpeg(),
        value: admin?.ffmpeg_path ?? '',
        note: info.transcoding ? admin?.encoders.join(', ') : m.settings_transcoding_off()
      },
      { ...folderFact(m.settings_data_dir(), admin?.data_dir), note: undefined },
      { label: m.settings_data_used(), value: formatBytes(used ?? 0) },
      { label: m.settings_metrics(), value: admin?.metrics ?? m.settings_metrics_off() }
    ];
  });
</script>

<Section title={m.settings_server()}>
  <Facts {items} />
  <ConfigNote />
</Section>
