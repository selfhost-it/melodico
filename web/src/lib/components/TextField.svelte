<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  /** A labelled text input with an optional hint or error, both tied to it for screen readers. */
  let {
    label,
    value = $bindable(''),
    hint,
    error,
    ...rest
  }: Omit<HTMLInputAttributes, 'value'> & {
    label: string;
    value?: string;
    hint?: string;
    error?: string;
  } = $props();

  const id = $props.id();
  const note = $derived(error ?? hint);
</script>

<div class="field">
  <label for={id}>{label}</label>
  <input
    {id}
    bind:value
    aria-invalid={error ? true : undefined}
    aria-describedby={note ? `${id}-note` : undefined}
    {...rest}
  />
  {#if note}<p id="{id}-note" class:error>{note}</p>{/if}
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  label {
    color: var(--text-3);
    font-size: var(--font-size-md);
    font-weight: 600;
  }

  input {
    box-sizing: border-box;
    height: 48px;
    padding: 0 14px;
    border: 1px solid var(--white-18);
    border-radius: var(--radius-xl);
    background: var(--surface-field);
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-lg);
  }

  input::placeholder {
    color: var(--text-muted);
  }

  input[aria-invalid='true'] {
    border-color: var(--danger);
  }

  p {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  p.error {
    color: var(--danger);
  }
</style>
