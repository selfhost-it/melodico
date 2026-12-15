<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';

  /** The search pill of the top bar: the label is for screen readers only, `shortcut` shows a key hint. */
  let {
    label,
    value = $bindable(''),
    shortcut,
    ...rest
  }: Omit<HTMLInputAttributes, 'value' | 'type'> & {
    label: string;
    value?: string;
    shortcut?: string;
  } = $props();
</script>

<!-- The pill shows the focus ring of the input (data-focus-ring). -->
<label class="search" data-focus-ring>
  <Icon name="search" size={18} />
  <span class="visually-hidden">{label}</span>
  <input type="search" bind:value {...rest} />
  {#if shortcut}<kbd aria-hidden="true">{shortcut}</kbd>{/if}
</label>

<style>
  .search {
    display: flex;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    height: var(--control-height);
    padding: 0 8px 0 16px;
    border: 1px solid var(--white-08);
    border-radius: var(--radius-full);
    background: var(--white-06);
    color: var(--text-muted);
  }

  .search:focus-within {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    outline: none;
  }

  input::placeholder {
    color: var(--text-muted);
  }

  kbd {
    padding: 3px 8px;
    border-radius: var(--radius-sm);
    background: var(--white-08);
    color: var(--text-3);
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: 600;
  }
</style>
