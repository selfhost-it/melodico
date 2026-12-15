<script lang="ts">
  import { DropdownMenu } from 'bits-ui';
  import Icon from './Icon.svelte';
  import MenuHead from './MenuHead.svelte';
  import MenuItems from './MenuItems.svelte';
  import type { IconName } from './icons';
  import type { MenuHeader, MenuItem } from './menu';

  /**
   * A menu behind an icon button ("Altre azioni"): arrows move, Enter picks, Escape closes. `label`
   * names the button; `header` and `menuLabel` name what the menu acts on.
   */
  let {
    label,
    icon = 'more',
    items,
    header,
    menuLabel,
    tabindex
  }: {
    label: string;
    icon?: IconName;
    items: MenuItem[];
    header?: MenuHeader;
    menuLabel?: string;
    /** The tab stop of the button, for a row of a virtual list (roving tabindex). */
    tabindex?: number;
  } = $props();

  // A plain button until the first click, and the menu mounts only open: a long list of rows, each
  // with its menu, stays light.
  let used = $state(false);
  let open = $state(false);
</script>

{#if !used}
  <button
    type="button"
    class="btn btn-icon"
    aria-label={label}
    aria-haspopup="menu"
    aria-expanded="false"
    {tabindex}
    onclick={() => (used = open = true)}
  >
    <Icon name={icon} />
  </button>
{:else}
  <DropdownMenu.Root bind:open>
    <DropdownMenu.Trigger class="btn btn-icon" aria-label={label} {tabindex}>
      <Icon name={icon} />
    </DropdownMenu.Trigger>
    {#if open}
      <DropdownMenu.Portal>
        <DropdownMenu.Content class="menu" sideOffset={8} align="end" aria-label={menuLabel}>
          {#if header}
            <MenuHead {header} />
            <DropdownMenu.Separator class="menu-separator" />
          {/if}
          <MenuItems {items} />
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    {/if}
  </DropdownMenu.Root>
{/if}
