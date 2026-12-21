<script lang="ts">
  /** A determinate progress bar, such as the scan in Settings ("Scansione in corso 42%"). */
  let { value, max = 100, label }: { value: number; max?: number; label: string } = $props();

  const percent = $derived(max === 0 ? 100 : Math.min(100, Math.max(0, (value / max) * 100)));
</script>

<div
  class="progress"
  role="progressbar"
  aria-label={label}
  aria-valuemin={0}
  aria-valuemax={max}
  aria-valuenow={Math.min(max, value)}
>
  <div class="fill" style:width="{percent}%"></div>
</div>

<style>
  .progress {
    height: 4px;
    border-radius: var(--radius-xs);
    background: var(--white-12);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    border-radius: var(--radius-xs);
    background: var(--progress-fill, var(--accent));
    transition: width var(--duration-medium) ease;
  }
</style>
