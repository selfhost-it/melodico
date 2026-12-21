<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';

  let { value, name, file }: { value: string; name: string; file?: string } = $props();
  let field = $state<HTMLTextAreaElement>();
  let copied = $state<string>();
  let failed = $state<string>();

  async function copy() {
    const text = value;
    try {
      await navigator.clipboard.writeText(text);
      copied = text;
      failed = undefined;
    } catch {
      field?.focus();
      field?.select();
      copied = undefined;
      failed = text;
    }
  }
</script>

{#snippet button()}
  <button type="button" aria-label={m.guide_copy({ name })} onclick={copy}>
    <Icon name={copied === value ? 'check' : 'copy'} size={15} />
    {#if file}{m.key_copy()}{/if}
  </button>
{/snippet}

<div>
  <div class="block" class:single={!file}>
    {#if file}
      <header>
        <code>{file}</code>
        {@render button()}
      </header>
    {/if}
    <textarea
      readonly
      wrap="off"
      rows={value.split('\n').length}
      aria-label={name}
      bind:this={field}
      {value}></textarea>
    {#if !file}{@render button()}{/if}
  </div>
  <div role="status">
    {#if copied === value}{m.guide_copied()}{:else if failed === value}{m.guide_copy_failed()}{/if}
  </div>
</div>

<style>
  .block {
    border: 1px solid var(--white-08);
    border-radius: var(--radius-2xl);
    background: var(--bg);
    color: var(--text-2);
    font-size: var(--font-size-sm);
  }
  .single,
  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-2) var(--space-2) 12px;
  }
  .single {
    border-radius: var(--radius-lg);
  }
  header {
    justify-content: space-between;
    color: var(--text-subtle);
    border-bottom: 1px solid var(--white-06);
    overflow-wrap: anywhere;
  }
  textarea {
    display: block;
    box-sizing: border-box;
    background: transparent;
    resize: none;
    color: inherit;
    font: 400 var(--font-size-sm)/1.7 var(--font-mono);
    width: 100%;
    min-width: 0;
    padding: 14px;
    border: 0;
    overflow: auto;
  }
  .single textarea {
    padding: 0;
  }
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    flex: none;
    min-width: 32px;
    min-height: 32px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-md);
    background: var(--white-06);
    color: var(--text-3);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  button:hover {
    background: var(--white-12);
  }
  [role='status']:not(:empty) {
    margin-top: var(--space-2);
    font-size: var(--font-size-md);
  }
</style>
