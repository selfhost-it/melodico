<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import { m } from '../../paraglide/messages';
  import type { Panel } from '../cover';
  import CoverCost from './CoverCost.svelte';
  import { atLimit, genOff, type GenerationError } from './panel';
  let {
    usage,
    description = $bindable(),
    busy,
    suggesting,
    suggested,
    generating,
    error,
    clear,
    suggest,
    generate
  }: {
    usage: Panel['usage'];
    description: string;
    busy: boolean;
    suggesting: boolean;
    suggested: boolean;
    generating: boolean;
    error?: GenerationError;
    clear: () => void;
    suggest: () => void;
    generate: () => void;
  } = $props();
  const disabled = $derived(genOff(description, busy, usage));
</script>

<div class="ai">
  <CoverCost {usage} />
  <div class="editor">
    <div class="heading">
      <label for="description">{m.cover_description()}</label>
      <button type="button" class="suggest" disabled={busy} onclick={suggest}>
        <span class:spin={suggesting}><Icon name="sparkles" size={16} /></span>
        {suggesting
          ? m.cover_suggesting()
          : suggested
            ? m.cover_suggest_again()
            : m.cover_suggest()}
      </button>
    </div>
    <textarea
      id="description"
      rows={3}
      maxlength={2000}
      bind:value={description}
      oninput={clear}
      placeholder={m.cover_description_placeholder()}
      aria-invalid={error ? true : undefined}
      aria-describedby={error ? 'rules generation-error' : 'rules'}></textarea>
    <p id="rules"><span><Icon name="lock" size={14} /></span>{m.cover_rules()}</p>
    {#if error}
      <div class="error" id="generation-error" role="alert">
        <strong>{error.title}</strong>
        {error.text}
      </div>
    {/if}
    <div class="actions">
      <button
        class="generate"
        type="button"
        {disabled}
        class:dim={disabled && !generating}
        onclick={generate}
      >
        <span class:spin={generating}><Icon name="sparkles" size={16} /></span>
        {generating ? m.cover_generating() : error ? m.cover_retry() : m.cover_generate()}
      </button>
      {#if usage.limit > 0 && atLimit(usage)}<span>{m.cover_limit_reached()}</span>{/if}
    </div>
  </div>
</div>

<style>
  .ai,
  .editor {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .editor {
    gap: 10px;
  }
  .heading,
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .heading {
    justify-content: space-between;
    gap: 4px 12px;
  }
  label {
    font-weight: 600;
    font-size: 13px;
    color: var(--text-3);
  }
  button {
    display: inline-flex;
    align-items: center;
    border: 0;
    border-radius: 999px;
    background: none;
    color: var(--text);
    font: 600 13px/1.45 var(--font-ui);
    cursor: pointer;
  }
  button:disabled {
    cursor: default;
  }
  .suggest {
    height: 32px;
    padding: 0 10px;
    gap: 6px;
    color: var(--accent);
  }
  .suggest:hover:enabled {
    background: var(--white-08);
  }
  .suggest:disabled,
  .dim {
    opacity: 0.5;
  }
  textarea {
    box-sizing: border-box;
    width: 100%;
    resize: vertical;
    min-height: 84px;
    padding: 12px 14px;
    border-radius: 12px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    background: #0f0f14;
    font: inherit;
    color: var(--text);
  }
  textarea:focus {
    border-color: rgba(255, 255, 255, 0.35);
  }
  textarea[aria-invalid='true'] {
    border-color: rgba(255, 106, 61, 0.5);
  }
  textarea::placeholder {
    color: var(--text-subtle);
  }
  p,
  .actions {
    margin: 0;
    color: var(--text-subtle);
    font-size: 12px;
  }
  p {
    display: flex;
    align-items: flex-start;
    gap: 6px;
  }
  p span,
  button span {
    display: grid;
  }
  p span {
    margin-top: 1px;
  }
  .error {
    padding: 10px 12px;
    border-radius: 12px;
    background: rgba(255, 106, 61, 0.08);
    border: 1px solid rgba(255, 138, 101, 0.3);
    font-size: 13px;
    color: #f2e4de;
  }
  strong {
    display: block;
    color: var(--danger-text);
    margin-bottom: 2px;
  }
  .generate {
    min-height: 40px;
    padding: 0 18px;
    gap: 8px;
    border: 1px solid rgba(255, 255, 255, 0.3);
    background: rgba(255, 255, 255, 0.06);
  }
  .generate:hover:enabled {
    border-color: rgba(255, 255, 255, 0.45);
  }
  .generate span {
    color: var(--accent);
  }
  .spin {
    animation: spin 1s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
