<script lang="ts">
  let {
    name,
    title,
    hint,
    checked,
    onchange,
    disabled = false
  }: {
    name: string;
    title: string;
    hint: string;
    checked: boolean;
    onchange: () => void;
    disabled?: boolean;
  } = $props();
  const id = $props.id();
</script>

<label class:checked class:disabled>
  <input
    type="radio"
    {name}
    {checked}
    {disabled}
    {onchange}
    aria-labelledby={id}
    aria-describedby={id + '-hint'}
  />
  <span><strong {id}>{title}</strong><span id={id + '-hint'}>{hint}</span></span>
</label>

<style>
  label {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 12px 14px;
    cursor: pointer;
    border: 1px solid var(--white-12);
    border-radius: 14px;
    overflow-wrap: anywhere;
  }
  .checked {
    background: color-mix(in srgb, var(--accent) 6%, transparent);
    border-color: color-mix(in srgb, var(--accent) 50%, transparent);
  }
  .disabled {
    cursor: default;
    color: var(--text-muted);
  }
  input {
    margin: 1px 0;
    width: 18px;
    height: 18px;
    flex: none;
    accent-color: var(--accent);
  }
  strong {
    display: block;
    font-weight: 600;
    margin-bottom: 3px;
  }
  span span {
    display: block;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
</style>
