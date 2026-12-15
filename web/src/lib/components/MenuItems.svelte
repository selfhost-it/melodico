<script lang="ts">
  import { DropdownMenu } from 'bits-ui';
  import Icon from './Icon.svelte';
  import type { MenuItem, MenuLabel } from './menu';

  /**
   * The entries of a menu, a context menu or a submenu: bits-ui shares its items, submenus and
   * separators between DropdownMenu and ContextMenu.
   */
  let { items }: { items: MenuItem[] } = $props();
</script>

{#snippet text(item: MenuLabel)}
  {#if item.icon}<Icon name={item.icon} size={18} />{/if}
  {#if item.hint}
    <span class="menu-text">{item.label}<span class="menu-hint">{item.hint}</span></span>
  {:else}
    {item.label}
  {/if}
{/snippet}

{#each items as item, i (i)}
  {#if 'separator' in item}
    <DropdownMenu.Separator class="menu-separator" />
  {:else if 'submenu' in item}
    <DropdownMenu.Sub>
      <DropdownMenu.SubTrigger class="menu-item">
        {@render text(item)}
        <Icon name="chevron-right" size={16} />
      </DropdownMenu.SubTrigger>
      <DropdownMenu.SubContent class="menu" sideOffset={6}>
        <item.submenu.component {...item.submenu.props} />
      </DropdownMenu.SubContent>
    </DropdownMenu.Sub>
  {:else if item.checked !== undefined}
    <DropdownMenu.CheckboxItem
      class="menu-item"
      checked={item.checked}
      disabled={item.disabled}
      onCheckedChange={item.onSelect}
    >
      {@render text(item)}
      {#if item.checked}<Icon name="check" size={18} />{/if}
    </DropdownMenu.CheckboxItem>
  {:else}
    <DropdownMenu.Item class="menu-item" disabled={item.disabled} onSelect={item.onSelect}>
      {@render text(item)}
    </DropdownMenu.Item>
  {/if}
{/each}
