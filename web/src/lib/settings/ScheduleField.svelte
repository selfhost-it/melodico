<script lang="ts">
  import TextField from '../components/TextField.svelte';
  import { m } from '../paraglide/messages';

  type Field = { type: 'time' } | { type: 'number'; min: number; max: number };
  let {
    label,
    value = $bindable(''),
    ...field
  }: Field & { label: string; value: string } = $props();

  // Let the browser check required, range and step. Show feedback only after a save attempt.
  let invalid = $state(false);
  const message = $derived(
    field.type === 'time'
      ? m.settings_invalid_time({ field: label })
      : m.settings_invalid_count({ field: label, min: field.min, max: field.max })
  );
</script>

<TextField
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
