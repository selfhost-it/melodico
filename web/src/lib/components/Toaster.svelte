<script lang="ts">
  import Icon from './Icon.svelte';
  import { act, dismiss, toasts } from './toast.svelte';

  /** The live region of the toasts: mount it once, in the layout. Screen readers announce each one. */
  let { dismissLabel }: { dismissLabel: string } = $props();
</script>

<div class="toaster" role="status" aria-live="polite">
  {#each toasts as t (t.id)}
    <div class="toast">
      <p>{t.message}</p>
      {#if t.action}
        <button type="button" class="btn btn-ghost" onclick={() => act(t)}>{t.action.label}</button>
      {/if}
      <button
        type="button"
        class="btn btn-icon"
        aria-label={dismissLabel}
        onclick={() => dismiss(t.id)}
      >
        <Icon name="close" size={16} />
      </button>
    </div>
  {/each}
</div>

<style>
  .toaster {
    position: fixed;
    z-index: 70;
    bottom: var(--space-6);
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    width: min(440px, calc(100% - 32px));
  }

  .toast {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 4px 4px 4px var(--space-4);
    border: 1px solid var(--white-12);
    border-radius: var(--radius-2xl);
    background: var(--surface-menu);
    box-shadow: var(--shadow-toast);
    animation: toast-in 0.2s var(--ease-out);
  }

  p {
    flex: 1;
    margin: 0;
    color: var(--text-2);
    font-size: var(--font-size-md);
  }

  @keyframes toast-in {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
</style>
