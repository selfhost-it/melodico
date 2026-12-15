<script lang="ts">
  import { ContextMenu } from 'bits-ui';
  import type { Snippet } from 'svelte';
  import MenuHead from './MenuHead.svelte';
  import MenuItems from './MenuItems.svelte';
  import type { MenuHeader, MenuItem } from './menu';

  /**
   * The menu of the right click on `children`. From the keyboard it opens with the context menu key
   * or Shift+F10 on anything focused inside. `header` and `menuLabel` name what it acts on.
   */
  let {
    items,
    header,
    menuLabel,
    children
  }: { items: MenuItem[]; header?: MenuHeader; menuLabel?: string; children: Snippet } = $props();

  // A menu without entries stays closed: a long press opens it without a contextmenu event, so
  // outside the items of a list (or before one is picked) there is nothing to show.
  let open = $state(false);

  // Browsers differ on whether these keys fire contextmenu: fire it once, near the focused element.
  function openFromKeyboard(event: KeyboardEvent) {
    if (event.key !== 'ContextMenu' && !(event.shiftKey && event.key === 'F10')) return;
    event.preventDefault();
    const target = event.target as HTMLElement;
    const r = target.getBoundingClientRect();
    target.dispatchEvent(
      new MouseEvent('contextmenu', {
        bubbles: true,
        cancelable: true,
        clientX: r.left + Math.min(r.width / 2, 24),
        clientY: r.top + r.height / 2
      })
    );
  }
</script>

<ContextMenu.Root bind:open={() => open, (value) => (open = value && items.length > 0)}>
  <ContextMenu.Trigger class="context-area" onkeydown={openFromKeyboard}>
    {@render children()}
  </ContextMenu.Trigger>
  <ContextMenu.Portal>
    <!-- Below the point rather than to its right (the default): shift() keeps a menu inside the
         screen only across its side, so on a phone a menu to the right of the finger ran past the
         edge. Below, it shifts sideways and flips above near the bottom. -->
    <ContextMenu.Content class="menu" side="bottom" collisionPadding={8} aria-label={menuLabel}>
      {#if header}
        <MenuHead {header} />
        <ContextMenu.Separator class="menu-separator" />
      {/if}
      <MenuItems {items} />
    </ContextMenu.Content>
  </ContextMenu.Portal>
</ContextMenu.Root>
