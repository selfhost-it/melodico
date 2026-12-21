<script lang="ts" generics="T extends string | number">
  let {
    label,
    items,
    value,
    onchange,
    hint
  }: {
    label: string;
    items: { value: T; label: string; color?: string; disabled?: boolean }[];
    value: T;
    onchange: (value: T) => void;
    hint?: string;
  } = $props();

  const id = $props.id();
</script>

<div class="choice">
  <span id="{id}-label">{label}</span>
  <div
    class="options"
    class:colors={!!items[0]?.color}
    role="radiogroup"
    aria-labelledby="{id}-label"
    aria-describedby={hint ? id + '-hint' : undefined}
  >
    {#each items as item (item.value)}
      <label>
        <input
          type="radio"
          name={id}
          value={item.value}
          checked={value === item.value}
          disabled={item.disabled}
          onkeydown={(event) => {
            if (event.key.startsWith('Arrow')) event.stopPropagation();
          }}
          onchange={() => onchange(item.value)}
        />
        {#if item.color}<span class="swatch" style:background={item.color}></span>{/if}
        {item.label}
      </label>
    {/each}
  </div>
  {#if hint}<span id="{id}-hint" class="hint">{hint}</span>{/if}
</div>

<style>
  .choice {
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-size: var(--font-size-md);
    color: var(--text-3);
    font-weight: 600;
  }
  .hint {
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
    font-weight: 400;
  }
  .options {
    max-width: 100%;
    box-sizing: border-box;
    display: flex;
    align-self: flex-start;
    flex-wrap: wrap;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--white-12);
    border-radius: 22px;
  }
  label {
    position: relative;
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    min-height: 36px;
    padding: 0 14px;
    border-radius: var(--radius-full);
    color: var(--text-2);
    cursor: pointer;
  }
  input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    cursor: inherit;
  }
  label:has(:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  label:has(:disabled) {
    opacity: 0.45;
    cursor: not-allowed;
  }
  label:has(:checked) {
    background: var(--text);
    color: var(--bg);
  }
  .colors {
    gap: 10px;
    padding: 0;
    border: 0;
  }
  .colors label {
    min-height: 40px;
    padding-left: 8px;
    border: 1px solid var(--white-18);
  }
  .colors label:has(:checked) {
    background: transparent;
    color: var(--text-2);
    border-color: var(--accent);
  }
  .swatch {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 2px rgba(0, 0, 0, 0.25);
  }
</style>
