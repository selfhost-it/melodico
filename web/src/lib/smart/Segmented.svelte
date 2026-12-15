<script lang="ts" generics="K">
  /** Two or more toggle buttons, one pressed: "tutte le regole" or "almeno una", "Sì" or "No". */
  let {
    label,
    options,
    value,
    onpick
  }: {
    label: string;
    options: { key: K; label: string }[];
    value: K;
    onpick: (key: K) => void;
  } = $props();
</script>

<span class="segmented" role="group" aria-label={label}>
  {#each options as option, i (i)}
    <button type="button" aria-pressed={value === option.key} onclick={() => onpick(option.key)}>
      {option.label}
    </button>
  {/each}
</span>

<style>
  .segmented {
    display: inline-flex;
    padding: 3px;
    border: 1px solid var(--white-14);
    border-radius: var(--radius-full);
  }

  button {
    min-height: 38px;
    padding: 0 var(--space-4);
    border: 0;
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text-2);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }

  button[aria-pressed='true'] {
    background: var(--text);
    color: var(--bg);
  }
</style>
