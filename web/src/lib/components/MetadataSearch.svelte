<script lang="ts">
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  let {
    field = $bindable(),
    query = $bindable(),
    label,
    placeholder,
    submit,
    disabled = false,
    onsearch
  }: {
    field: HTMLInputElement | undefined;
    query: string;
    label: string;
    placeholder: string;
    submit: string;
    disabled?: boolean;
    onsearch: (query: string) => void;
  } = $props();
</script>

<form
  class="search"
  onsubmit={(event) => {
    event.preventDefault();
    if (!disabled) onsearch(query);
  }}
>
  <label class="field" data-focus-ring>
    <Icon name="search" size={18} />
    <span class="visually-hidden">{label}</span>
    <input type="search" bind:value={query} bind:this={field} {placeholder} maxlength={200} />
  </label>
  <Button type="submit" variant="primary" {disabled}>{submit}</Button>
</form>

<style>
  .search {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .field {
    flex: 1;
    /* The field narrows on a phone: "Cerca" stays inside the dialog. */
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 48px;
    padding: 0 14px;
    border: 1px solid var(--white-18);
    border-radius: 12px;
    background: var(--surface-field);
    color: var(--text-muted);
  }

  .field:focus-within {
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
    font-size: var(--font-size-base);
    outline: none;
  }
</style>
