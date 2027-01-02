<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { conflictTitle, type Resume } from './conflict';
  import { reviewIssues } from './importing';

  let { kind, resume, close }: { kind: string; resume: Resume; close: () => void } = $props();
  let action: HTMLButtonElement;
  onMount(() => action.focus());
</script>

<div class="block">
  <Icon name="alert" size={22} />
  <div role="alert">
    <strong>{conflictTitle(kind)}</strong>
    <p>{resume.restore ? m.deezer_sync_restore() : m.deezer_sync_import()}</p>
  </div>
  <button
    type="button"
    class="btn btn-primary"
    bind:this={action}
    onclick={() => {
      close();
      void reviewIssues(resume);
    }}
  >
    {m.deezer_sync_review()}
  </button>
</div>

<style>
  .block {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 14px;
    padding: 18px;
    border: 1px solid rgba(242, 193, 78, 0.35);
    border-radius: 16px;
    background: rgba(242, 193, 78, 0.08);
  }
  .block :global(svg) {
    color: #f2c14e;
  }
  div[role='alert'] {
    flex: 1 1 17rem;
    min-width: 0;
  }
  p {
    margin: 4px 0 0;
    color: var(--text-2);
    font-size: var(--font-size-md);
  }
  button {
    white-space: normal;
    margin-left: auto;
  }
</style>
