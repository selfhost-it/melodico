<script lang="ts" generics="T extends string">
  /**
   * One of a few values, as a row of pressed buttons (the role picker of the Users page). An item
   * with `color` shows its swatch before its name.
   */
  let {
    label,
    items,
    value,
    onchange
  }: {
    label: string;
    items: { value: T; label: string; color?: string }[];
    value: T;
    onchange: (value: T) => void;
  } = $props();

  const id = $props.id();
</script>

<div class="choice">
  <span id="{id}-label" class="label">{label}</span>
  <div class="options" role="group" aria-labelledby="{id}-label">
    {#each items as item (item.value)}
      <button
        type="button"
        aria-pressed={item.value === value}
        onclick={() => onchange(item.value)}
      >
        {#if item.color}<span class="swatch" style:background={item.color}></span>{/if}
        {item.label}
      </button>
    {/each}
  </div>
</div>

<style>
  .choice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }

  .label {
    font-weight: 600;
  }

  .options {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--white-14);
    border-radius: var(--radius-full);
  }

  button {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    min-height: 36px;
    padding: 0 14px;
    border: 0;
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text-2);
    font: inherit;
    font-size: var(--font-size-md);
    font-weight: 600;
    cursor: pointer;
  }

  button[aria-pressed='true'] {
    background: var(--text);
    color: var(--bg);
  }

  .swatch {
    width: 14px;
    height: 14px;
    border-radius: 50%;
  }
</style>
