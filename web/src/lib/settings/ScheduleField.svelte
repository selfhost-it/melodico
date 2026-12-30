<script lang="ts">
  import TextField from '../components/TextField.svelte';
  import { m } from '../paraglide/messages';

  type Field = { type: 'time' } | { type: 'number'; min: number; max: number };
  let {
    label,
    hint,
    value = $bindable(''),
    ...field
  }: Field & { label: string; hint?: string; value: string } = $props();

  // Let the browser check required, range and step. Show feedback only after a save attempt.
  let invalid = $state(false);
  const message = $derived(
    field.type === 'time'
      ? m.settings_invalid_time({ field: label })
      : m.settings_invalid_count({ field: label, min: field.min, max: field.max })
  );
</script>

<div>
  <TextField
    {hint}
    {...field}
    {label}
    bind:value
    required
    error={invalid ? message : undefined}
    oninvalid={() => (invalid = true)}
    oninput={(event) => {
      if (invalid) invalid = !event.currentTarget.validity.valid;
    }}
  />
</div>

<style>
  div {
    padding-block: 10px;
    border-top: 1px solid var(--white-07);
  }
  div :global(.field) {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 6.5rem;
    grid-template-rows: 1fr 1fr;
    column-gap: var(--space-4);
    row-gap: 2px;
    align-items: center;
    overflow-wrap: anywhere;
  }
  div :global(.field:has(p)) {
    grid-template-rows: auto auto;
  }
  div :global(label) {
    grid-row: 1/3;
    font-size: inherit;
    color: inherit;
  }
  div :global(.field:has(p) label) {
    grid-row: 1;
    align-self: end;
  }
  div :global(p) {
    grid-row: 2;
    align-self: start;
    font-size: var(--font-size-sm);
  }
  div :global(input) {
    grid-area: 1/2/3/3;
    width: 100%;
    padding-inline: 6px;
    min-width: 0;
    font-size: var(--font-size-md);
  }
</style>
