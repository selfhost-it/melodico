<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  /** A filter pill: a toggle button; the caller keeps `pressed` in step with its filter. */
  let {
    pressed = false,
    count,
    children,
    ...rest
  }: HTMLButtonAttributes & { pressed?: boolean; count?: number; children: Snippet } = $props();
</script>

<button type="button" class="chip" aria-pressed={pressed} {...rest}>
  {@render children()}
  {#if count !== undefined}<span class="count num">{count}</span>{/if}
</button>

<style>
  .chip {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    min-height: 40px;
    padding: 0 var(--space-4);
    border: 1px solid var(--white-14);
    border-radius: var(--radius-full);
    background: var(--white-04);
    color: var(--text-2);
    font: inherit;
    font-size: var(--font-size-md);
    font-weight: 600;
    cursor: pointer;
    transition:
      border-color var(--duration-fast) ease,
      background var(--duration-fast) ease;
  }

  .chip:hover {
    border-color: var(--white-40);
  }

  .chip[aria-pressed='true'] {
    border-color: var(--text);
    background: var(--text);
    color: var(--bg);
  }

  .count {
    font-weight: 500;
    opacity: 0.75;
  }
</style>
