<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';

  /**
   * A password with its label, as on the sign-in page: a button shows and hides it, and a hint or an error
   * below it is tied to it for screen readers. `invalid` marks it without a message of its own.
   */
  let {
    label,
    value = $bindable(''),
    hint,
    error,
    invalid = false,
    autocomplete
  }: {
    label: string;
    value?: string;
    hint?: string;
    error?: string;
    invalid?: boolean;
    autocomplete: 'current-password' | 'new-password';
  } = $props();

  const id = $props.id();
  let shown = $state(false);
  const note = $derived(error ?? hint);
</script>

<div class="field">
  <label for={id}>{label}</label>
  <div class="box">
    <input
      {id}
      type={shown ? 'text' : 'password'}
      bind:value
      {autocomplete}
      aria-invalid={error || invalid ? true : undefined}
      aria-describedby={note ? `${id}-note` : undefined}
    />
    <button
      type="button"
      class="eye"
      aria-label={shown ? m.password_hide() : m.password_show()}
      aria-pressed={shown}
      onclick={() => (shown = !shown)}
    >
      <Icon name={shown ? 'eye-off' : 'eye'} />
    </button>
  </div>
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

  .box {
    position: relative;
  }

  input {
    box-sizing: border-box;
    width: 100%;
    /* The size of TextField, which the other fields of the page use. */
    height: 48px;
    padding: 0 52px 0 14px;
    border: 1px solid var(--white-18);
    border-radius: var(--radius-xl);
    background: var(--surface-field);
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-lg);
  }

  input[aria-invalid='true'] {
    border-color: var(--danger);
  }

  .eye {
    position: absolute;
    top: 2px;
    right: 2px;
    display: grid;
    width: var(--control-height);
    height: var(--control-height);
    place-items: center;
    border: 0;
    border-radius: var(--radius-lg);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }

  .eye:hover {
    background: var(--white-06);
    color: var(--text);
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
