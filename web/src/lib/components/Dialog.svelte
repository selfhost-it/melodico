<script lang="ts">
  import { Dialog } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';

  /**
   * A modal dialog: focus stays inside, Escape or the close button closes it and the focus goes back to
   * the trigger. `trigger` renders the opening control with the props it receives. `initialFocus` names
   * the control that takes the focus when it opens, else the first one does; `wide` makes room for a
   * list with covers. The title, `subhead` and `footer` stay in place; the description and `children`
   * scroll between them.
   */
  let {
    open = $bindable(false),
    title,
    description,
    closeLabel,
    trigger,
    initialFocus,
    wide = false,
    xl = false,
    busy = false,
    returnFocus,
    subhead,
    footer,
    children
  }: {
    open?: boolean;
    title: string;
    description?: string;
    closeLabel: string;
    trigger?: Snippet<[Record<string, unknown>]>;
    initialFocus?: () => HTMLElement | undefined;
    wide?: boolean;
    xl?: boolean;
    busy?: boolean;
    returnFocus?: () => HTMLElement | undefined;
    subhead?: Snippet;
    footer?: Snippet;
    children: Snippet;
  } = $props();

  let content = $state<HTMLElement | null>(null);
</script>

<Dialog.Root bind:open>
  {#if trigger}
    <Dialog.Trigger>
      {#snippet child({ props })}{@render trigger(props)}{/snippet}
    </Dialog.Trigger>
  {/if}
  <Dialog.Portal>
    <Dialog.Overlay class="dialog-overlay" />
    <Dialog.Content
      bind:ref={content}
      class={xl ? 'dialog dialog-xl' : wide ? 'dialog dialog-wide' : 'dialog'}
      onCloseAutoFocus={(event) => {
        const target = returnFocus?.();
        if (target) {
          event.preventDefault();
          target.focus();
        }
      }}
      onOpenAutoFocus={(event) => {
        const target =
          initialFocus?.() ??
          content?.querySelector<HTMLElement>('button, [href], input, select, textarea');
        if (target) {
          event.preventDefault();
          // Firefox shows no ring on a focus by script before the first Tab.
          target.focus({ focusVisible: true } as FocusOptions);
        }
      }}
    >
      <div class="dialog-head">
        {#if xl}
          <div class="dialog-heading">
            <Dialog.Title class="dialog-title">{title}</Dialog.Title>
            {@render subhead?.()}
          </div>
        {:else}
          <Dialog.Title class="dialog-title">{title}</Dialog.Title>
        {/if}
        <Dialog.Close disabled={busy} class="btn btn-icon" aria-label={closeLabel}>
          <Icon name="close" size={18} />
        </Dialog.Close>
      </div>
      {#if !xl}{@render subhead?.()}{/if}
      <div class="dialog-body">
        {#if description}
          <Dialog.Description class="dialog-description">{description}</Dialog.Description>
        {/if}
        {@render children()}
      </div>
      {#if footer}
        <div class="dialog-foot">{@render footer()}</div>
      {/if}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
