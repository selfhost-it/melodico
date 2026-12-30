<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Switch } from 'bits-ui';

  /** An on/off setting with its label and an optional description. */
  let {
    checked = $bindable(false),
    label,
    description,
    note,
    disabled = false
  }: {
    checked?: boolean;
    label: string;
    description?: string;
    note?: Snippet;
    disabled?: boolean;
  } = $props();

  const id = $props.id();
</script>

<div class="row">
  <span class="text">
    <label for={id}>{label}</label>
    {#if description}<span id="{id}-description" class="description">{description}</span>{/if}
    {#if note}<span class="description">{@render note()}</span>{/if}
  </span>
  <Switch.Root
    {id}
    bind:checked
    {disabled}
    class="switch"
    aria-describedby={description ? `${id}-description` : undefined}
  >
    <Switch.Thumb class="switch-thumb" />
  </Switch.Root>
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    min-height: 56px;
  }

  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  label {
    font-weight: 600;
  }

  .description {
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
</style>
