<script lang="ts">
  import { icons, type IconName, type IconPath } from './icons';

  /** A decorative icon of the design: the control around it carries the accessible name. */
  let {
    name,
    size = 20,
    filled = false
  }: { name: IconName; size?: number; filled?: boolean } = $props();

  const paths: IconPath[] = $derived(icons[name]);
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={filled ? 'currentColor' : 'none'}
  stroke="currentColor"
  stroke-width="1.8"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  <!-- One path without a loop: most icons have one, and a table shows a few in each of its rows. -->
  {#if paths.length === 1}
    {@const p = paths[0]}
    {@const filledPath = typeof p !== 'string'}
    <path
      d={filledPath ? p.fill : p}
      fill={filledPath ? 'currentColor' : undefined}
      stroke={filledPath ? 'none' : undefined}
    />
  {:else}
    {#each paths as p, i (i)}
      {#if typeof p === 'string'}
        <path d={p} />
      {:else}
        <path d={p.fill} fill="currentColor" stroke="none" />
      {/if}
    {/each}
  {/if}
</svg>
