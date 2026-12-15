<script lang="ts">
  import Icon from '../components/Icon.svelte';

  /**
   * The checkbox of a row of the Tracks page, or of its header: `mixed` when some of the rows are in. Space
   * toggles it, as any button; `onclick` gets the event for Shift.
   */
  let {
    checked,
    label,
    tabindex,
    onclick
  }: {
    checked: boolean | 'mixed';
    label: string;
    /** For a row of a virtual list (roving tabindex). */
    tabindex?: number;
    onclick: (e: MouseEvent) => void;
  } = $props();
</script>

<button
  type="button"
  role="checkbox"
  class="pick"
  aria-checked={checked}
  aria-label={label}
  {tabindex}
  {onclick}
>
  <span class="box" class:on={checked !== false}>
    {#if checked === 'mixed'}
      <Icon name="minus" size={13} />
    {:else if checked}
      <Icon name="check" size={13} />
    {/if}
  </span>
</button>

<style>
  .pick {
    display: grid;
    place-items: center;
    width: 36px;
    height: var(--control-height);
    padding: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
  }

  .box {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    box-sizing: border-box;
    border: 1.5px solid var(--text-muted);
    border-radius: 5px;
    color: var(--on-accent);
  }

  .box.on {
    border-color: var(--accent);
    background: var(--accent);
  }

  .box :global(svg) {
    stroke-width: 3;
  }
</style>
