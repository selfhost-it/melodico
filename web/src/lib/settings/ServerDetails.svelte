<script lang="ts">
  import type { components } from '../api/schema';
  import { formatBytes } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import ConfigNote from './ConfigNote.svelte';
  import { dataUsedQuery } from './settings';

  let { info }: { info: components['schemas']['ServerInfo'] } = $props();
  // This component exists only during an explicit request to see details.
  const used = dataUsedQuery(() => !!info.admin);
  const items = $derived([
    { label: m.settings_https(), value: info.secure_context ? m.settings_yes() : m.settings_no() },
    {
      label: m.settings_ffmpeg(),
      value: info.admin?.ffmpeg_path,
      note: info.transcoding ? info.admin?.encoders.join(', ') : m.settings_transcoding_off()
    },
    { label: m.settings_data_dir(), value: info.admin?.data_dir.path },
    {
      label: m.settings_data_used(),
      value: used.isPending ? m.state_loading() : used.data == null ? '—' : formatBytes(used.data)
    },
    { label: m.settings_metrics(), value: info.admin?.metrics ?? m.settings_metrics_off() }
  ]);
</script>

<div class="details">
  <dl aria-label={m.settings_server_data()}>
    {#each items as item (item.label)}
      <div>
        <dt>{item.label}</dt>
        <dd>
          {item.value}{#if item.note}<span>{item.note}</span>{/if}
        </dd>
      </div>
    {/each}
  </dl>
  <ConfigNote />
</div>

<style>
  .details {
    margin-top: 14px;
    padding: 18px 20px;
    border: 1px solid var(--white-07);
    border-radius: var(--radius-3xl);
    background: var(--surface-raised);
  }
  dl {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 16px 24px;
    margin: 0 0 14px;
  }
  dt,
  span {
    display: block;
    font-size: var(--font-size-sm);
    color: var(--text-subtle);
  }
  dd {
    margin: 3px 0 0;
    font-weight: 600;
    color: var(--text-2);
    overflow-wrap: anywhere;
  }
  @media (max-width: 640px) {
    dl {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
