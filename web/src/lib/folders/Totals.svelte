<script lang="ts">
  import { formatBytes, formatDuration, formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { totals } from './folders';
  import { folderQuery } from './query';

  /** The figures of the music folder under the title. */
  const root = folderQuery(() => '');
  const sums = $derived(root.data && totals(root.data.entries));
</script>

{#if sums}
  <dl>
    <div>
      <dt>{m.folders_stat_top()}</dt>
      <dd>{formatNumber(sums.folders)}</dd>
    </div>
    <div>
      <dt>{m.folders_stat_audio()}</dt>
      <dd>{formatNumber(sums.tracks)}</dd>
    </div>
    <div>
      <dt>{m.folders_stat_space()}</dt>
      <dd>{formatBytes(sums.size)}</dd>
    </div>
    <div>
      <dt>{m.folders_stat_duration()}</dt>
      <dd>{formatDuration(sums.seconds)}</dd>
    </div>
  </dl>
{/if}

<style>
  dl {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 40px;
    margin: calc(-1 * var(--space-2)) 0 var(--space-6);
  }

  div {
    display: flex;
    flex-direction: column-reverse;
    gap: 2px;
  }

  dt {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  dd {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--font-size-h3);
    font-variant-numeric: tabular-nums;
    font-weight: 700;
    letter-spacing: -0.02em;
  }
</style>
