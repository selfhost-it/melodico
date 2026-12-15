<script lang="ts">
  import { Select } from 'bits-ui';
  import Icon from './Icon.svelte';

  /**
   * A single choice from a list, in the style of the "Ordina:" button of the Albums page: the label and
   * the value both show and both name the control; with `hideLabel` only the value shows, as on the
   * pills of the rules editor.
   */
  let {
    items,
    value = $bindable(''),
    label,
    placeholder = '',
    hideLabel = false,
    onchange
  }: {
    items: { value: string; label: string }[];
    value?: string;
    label: string;
    placeholder?: string;
    hideLabel?: boolean;
    onchange?: (value: string) => void;
  } = $props();

  const id = $props.id();
  const selected = $derived(items.find((i) => i.value === value)?.label ?? placeholder);
</script>

<Select.Root type="single" bind:value {items} onValueChange={onchange}>
  <Select.Trigger class="btn btn-secondary select" aria-labelledby="{id}-label {id}-value">
    <span id="{id}-label" class={hideLabel ? 'visually-hidden' : 'select-label'}>{label}</span>
    <span id="{id}-value">{selected}</span>
    <Icon name="chevron-down" size={16} />
  </Select.Trigger>
  <Select.Portal>
    <Select.Content class="menu" sideOffset={8}>
      <Select.Viewport>
        {#each items as item (item.value)}
          <Select.Item class="menu-item" value={item.value} label={item.label}>
            {#snippet children({ selected })}
              {item.label}
              {#if selected}<Icon name="check" size={16} />{/if}
            {/snippet}
          </Select.Item>
        {/each}
      </Select.Viewport>
    </Select.Content>
  </Select.Portal>
</Select.Root>
