<script lang="ts">
  import { goto } from '$app/navigation';
  import { DropdownMenu } from 'bits-ui';
  import Icon from '../components/Icon.svelte';
  import type { IconName } from '../components/icons';
  import NavLink from './NavLink.svelte';

  let {
    label,
    icon,
    items,
    current,
    open,
    ontoggle,
    collapsed
  }: {
    label: string;
    icon: IconName;
    items: readonly { href: string; icon: IconName; label: string }[];
    current?: string;
    open: boolean;
    ontoggle: () => void;
    collapsed: boolean;
  } = $props();

  const id = $props.id();
  const active = $derived(items.some((item) => item.href === current));

  function visit(href: string) {
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- Sidebar resolves the links
    void goto(href);
  }
</script>

{#if collapsed}
  <DropdownMenu.Root>
    <DropdownMenu.Trigger
      class="nav-group-button"
      data-active={active}
      aria-label={label}
      title={label}
    >
      <Icon name={icon} />
    </DropdownMenu.Trigger>
    <DropdownMenu.Portal>
      <DropdownMenu.Content
        class="menu nav-group-menu"
        side="right"
        align="start"
        sideOffset={8}
        aria-label={label}
      >
        {#each items as item (item.href)}
          <DropdownMenu.Item
            class="menu-item"
            aria-current={current === item.href ? 'page' : undefined}
            onSelect={() => visit(item.href)}
          >
            <Icon name={item.icon} size={18} />{item.label}
          </DropdownMenu.Item>
        {/each}
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  </DropdownMenu.Root>
{:else}
  <button
    type="button"
    class="nav-group-button"
    data-active={active}
    aria-expanded={open}
    aria-controls={id}
    onclick={ontoggle}
  >
    <Icon name={icon} />{label}
    <span class="arrow" class:open><Icon name="chevron-down" size={16} /></span>
  </button>
  <div {id} class="group-list" class:open inert={!open}>
    <div class="items">
      {#each items as item (item.href)}
        <NavLink {...item} current={item.href === current} sub />
      {/each}
    </div>
  </div>
{/if}

<style>
  :global(.nav-group-menu .menu-item) {
    box-sizing: border-box;
  }

  :global(.nav-group-button) {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 40px;
    padding: 10px 12px;
    border: 0;
    border-radius: var(--radius-lg);
    background: transparent;
    color: var(--text-3);
    font: inherit;
    font-weight: 500;
    line-height: 20px;
    cursor: pointer;
  }

  :global(.nav-group-button:hover) {
    background: var(--white-06);
  }

  :global(.nav-group-button[data-active='true']) {
    color: var(--text-strong);
    font-weight: 600;
  }

  :global(.collapsed .nav-group-button) {
    justify-content: center;
  }

  :global(.collapsed .nav-group-button[data-active='true']) {
    background: var(--white-08);
  }

  .arrow {
    display: flex;
    margin-left: auto;
    color: var(--text-subtle);
    transform: rotate(-90deg);
    transition: transform 240ms var(--ease-out);
  }

  .arrow.open {
    transform: rotate(0);
  }

  .group-list {
    display: grid;
    grid-template-rows: 0fr;
    visibility: hidden;
    transition:
      grid-template-rows 240ms var(--ease-out),
      visibility 0s 240ms;
  }

  .group-list.open {
    grid-template-rows: 1fr;
    visibility: visible;
    transition-delay: 0s;
  }

  .items {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
    overflow: hidden;
  }
</style>
