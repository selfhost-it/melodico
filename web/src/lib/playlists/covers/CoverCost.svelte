<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import ProgressBar from '../../components/ProgressBar.svelte';
  import { m } from '../../paraglide/messages';
  import type { Panel } from '../cover';
  import { atLimit, usageText } from './panel';

  let { usage }: { usage: Panel['usage'] } = $props();
</script>

<div class="cost" role="note">
  <span class="icon"><Icon name="dollar" size={18} /></span>
  <div class="content">
    <p><strong>{m.cover_cost_title()}</strong> {m.cover_cost_text()}</p>
    <div class="usage" class:full={atLimit(usage)}>
      <ProgressBar value={usage.used} max={usage.limit} label={m.cover_usage_label()} />
      <span aria-live="polite">{usageText(usage)}</span>
    </div>
  </div>
</div>

<style>
  .cost {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 12px 14px;
    border: 1px solid var(--danger-border);
    border-radius: 14px;
    background: color-mix(in srgb, #ff6a3d 10%, var(--surface-dialog));
  }
  .icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: #ff6a3d;
    color: #0b0b0f;
  }
  .content {
    flex: 1;
    min-width: 0;
  }
  p {
    margin: 0 0 8px;
    color: #f2e4de;
    font-size: 13px;
  }
  strong {
    color: #ffd2c2;
  }
  .usage {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 12px;
    color: #c9b5ae;
    --progress-fill: var(--danger-text);
  }
  .usage.full {
    --progress-fill: var(--danger);
  }
  .usage :global(.progress) {
    flex: 1;
    min-width: 40px;
  }
</style>
