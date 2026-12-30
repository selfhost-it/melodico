<script lang="ts">
  import { DropdownMenu } from 'bits-ui';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import type { Sort } from './state';

  let {
    sorts,
    sort,
    contribute,
    first,
    onsort,
    ontoggle
  }: {
    sorts: { value: Sort; label: string }[];
    sort: Sort;
    contribute: boolean;
    first: boolean;
    onsort: (value: Sort) => void;
    ontoggle: () => void;
  } = $props();

  // Set the starting row as soon as the menu focuses its first radio. A
  // later focus change (including during the opening animation) is the user's.
  let opening = false;
  function focusSelection(event: FocusEvent) {
    if (!opening || !(event.target instanceof HTMLElement)) return;
    if (!event.target.matches('[role="menuitemradio"]')) return;
    opening = false;
    if (event.currentTarget instanceof HTMLElement)
      event.currentTarget
        .querySelector<HTMLElement>('[role="menuitemradio"][aria-checked="true"]')
        ?.focus();
  }

  const label = $derived(sorts.find((item) => item.value === sort)!.label);
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger
    onkeydown={(event) => (opening = ['Enter', ' ', 'ArrowDown'].includes(event.key))}
    onpointerdown={() => (opening = false)}
    class="btn btn-secondary select album-sort"
    aria-label={first ? m.albums_sort_first({ sort: label }) : `${m.albums_sort()} ${label}`}
  >
    <span class="select-label">{m.albums_sort()}</span>
    {#if first}<span class="heart"><Icon name="heart" size={15} filled /></span>{/if}
    <span>{label}</span>
    <Icon name="chevron-down" size={16} />
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content
      onfocusin={focusSelection}
      class="menu album-sort-menu"
      align="end"
      sideOffset={8}
      collisionPadding={8}
      aria-label={m.albums_sort()}
    >
      <DropdownMenu.RadioGroup value={sort}>
        {#each sorts as item (item.value)}
          <DropdownMenu.RadioItem
            class="menu-item"
            value={item.value}
            onSelect={() => onsort(item.value)}
          >
            <span>{item.label}</span>
            {#if item.value === sort}<Icon name="check" size={16} />{/if}
          </DropdownMenu.RadioItem>
        {/each}
      </DropdownMenu.RadioGroup>
      {#if contribute}
        <DropdownMenu.Separator class="menu-separator" />
        <DropdownMenu.CheckboxItem class="menu-item" checked={first} onCheckedChange={ontoggle}>
          <span class="check" class:on={first} aria-hidden="true">
            {#if first}<Icon name="check" size={16} />{/if}
          </span>
          {m.albums_favorites_first()}
        </DropdownMenu.CheckboxItem>
      {/if}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>

<style>
  :global(.album-sort-menu .menu-item) {
    box-sizing: border-box;
  }
  .heart {
    flex: none;
    display: flex;
    color: var(--accent);
  }
  :global(.album-sort > svg) {
    flex: none;
  }
  .check {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border: 1px solid var(--white-40);
    border-radius: var(--radius-sm);
    color: var(--on-accent);
  }
  .check.on {
    border-color: var(--accent);
    background: var(--accent);
  }
</style>
