<script lang="ts">
  import { Dialog } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';

  let {
    title,
    trigger,
    label,
    disabled = false,
    onopen,
    fallbackFocus,
    pill,
    children
  }: {
    title: string;
    trigger: Snippet;
    label?: string;
    disabled?: boolean;
    onopen: () => void;
    fallbackFocus?: () => HTMLElement | null;
    pill: Snippet;
    children: Snippet;
  } = $props();
</script>

<Dialog.Root
  onOpenChange={(open) => {
    if (open) onopen();
  }}
>
  <Dialog.Trigger class="btn btn-secondary guide-trigger" {disabled} aria-label={label}>
    {@render trigger()}
  </Dialog.Trigger>
  <Dialog.Portal>
    <Dialog.Overlay class="guide-overlay" />
    <Dialog.Content
      class="guide-drawer"
      onCloseAutoFocus={(event) => {
        const target = fallbackFocus?.();
        if (target) {
          event.preventDefault();
          target.focus();
        }
      }}
    >
      <header>
        <div>
          <Dialog.Description class="guide-eyebrow">{m.guide_title()}</Dialog.Description>
          <Dialog.Title class="guide-title">{title}</Dialog.Title>
          {@render pill()}
        </div>
        <Dialog.Close class="btn btn-icon" aria-label={m.close()}>
          <Icon name="close" size={18} />
        </Dialog.Close>
      </header>
      {@render children()}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<style>
  :global(.guide-trigger) {
    min-height: 36px;
    padding: 0 14px;
    font-size: var(--font-size-md);
  }
  :global(.guide-overlay) {
    position: fixed;
    inset: 0;
    z-index: 84;
    background: rgba(0, 0, 0, 0.55);
  }
  :global(.guide-drawer) {
    position: fixed;
    inset: 0 0 0 auto;
    z-index: 85;
    box-sizing: border-box;
    overflow-y: auto;
    overscroll-behavior: contain;
    width: min(600px, 100%);
    padding: 28px 36px;
    border-left: 1px solid var(--white-08);
    background: var(--surface-raised);
    box-shadow: var(--shadow-dialog);
  }
  @media (max-width: 599px) {
    :global(.guide-drawer) {
      padding: 24px 16px;
    }
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: var(--space-3);
    margin-bottom: 22px;
  }
  header div {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  header :global(.btn) {
    flex: none;
    background: var(--white-06);
    width: 40px;
    min-height: 40px;
  }
  :global(.guide-eyebrow) {
    margin: 0;
    font-weight: 600;
    font-size: var(--font-size-sm);
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--text-subtle);
  }
  :global(.guide-title) {
    margin: 0;
    font: 700 1.75rem/1.1 var(--font-display);
    letter-spacing: var(--tracking-display);
    overflow-wrap: anywhere;
  }
  :global(.guide-services) {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-bottom: 22px;
  }
  :global(.guide-drawer [role='tab']) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text-2);
    font: 600 var(--font-size-sm)/1.4 var(--font-ui);
    cursor: pointer;
  }
  :global(.guide-services [role='tab']) {
    min-height: 32px;
    border: 1px solid var(--white-18);
  }
  :global(.guide-drawer [role='tab'][aria-selected='true']) {
    color: var(--on-accent);
    background: var(--text);
  }
</style>
