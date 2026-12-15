<script lang="ts">
  import { DropdownMenu } from 'bits-ui';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { columnsFor, defaultColumns, toggled, type Column } from './columns';

  /**
   * "Scegli le colonne": the optional columns to show, and the defaults back. A listener
   * (`contribute` false) has no "Il tuo voto".
   */
  let {
    chosen,
    contribute,
    onchange
  }: { chosen: readonly Column[]; contribute: boolean; onchange: (columns: Column[]) => void } =
    $props();

  const id = $props.id();
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger class="btn btn-icon" aria-label={m.tracks_columns()}>
    <Icon name="columns" />
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content
      class="menu"
      sideOffset={8}
      align="end"
      aria-label={m.tracks_columns()}
      aria-describedby="{id}-note"
    >
      <DropdownMenu.Group>
        <DropdownMenu.GroupHeading class="menu-label">
          {m.tracks_columns_visible()}
        </DropdownMenu.GroupHeading>
        {#each columnsFor(contribute) as column (column.key)}
          <DropdownMenu.CheckboxItem
            class="menu-item"
            closeOnSelect={false}
            checked={chosen.includes(column.key)}
            onCheckedChange={() => onchange(toggled(chosen, column.key))}
          >
            {#snippet children({ checked })}
              <span class="check" class:on={checked} aria-hidden="true">
                {#if checked}<Icon name="check" size={16} />{/if}
              </span>
              {column.label()}
            {/snippet}
          </DropdownMenu.CheckboxItem>
        {/each}
      </DropdownMenu.Group>
      <DropdownMenu.Separator class="menu-separator" />
      <p id="{id}-note" class="note" aria-hidden="true">{m.tracks_columns_note()}</p>
      <DropdownMenu.Item class="menu-item" onSelect={() => onchange([...defaultColumns])}>
        <Icon name="refresh" size={18} />
        {m.tracks_columns_reset()}
      </DropdownMenu.Item>
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>

<style>
  :global(.menu .menu-label) {
    margin: 0;
    padding: var(--space-2) var(--space-3);
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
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

  .note {
    max-width: 16rem;
    margin: 0;
    padding: var(--space-2) var(--space-3);
    color: var(--text-muted);
    font-size: var(--font-size-xs);
  }
</style>
