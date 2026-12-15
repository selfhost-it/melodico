<script lang="ts">
  import { DropdownMenu } from 'bits-ui';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { savePrefs } from '../shell/session';
  import { DEFAULT_COLUMNS, toggleColumn, type Column } from './tracks';

  /**
   * "Scegli le colonne": shows or hides the columns of `choices`. `shown` is the choice
   * of every track list (`tracks_columns`), so it keeps the columns of the other lists too.
   */
  let { shown, choices }: { shown: Column[]; choices: { column: Column; label: string }[] } =
    $props();
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger
    class="btn btn-icon columns-trigger"
    aria-label={m.album_columns()}
    title={m.album_columns()}
  >
    <Icon name="columns" size={18} />
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content
      class="menu"
      sideOffset={8}
      align="end"
      aria-label={m.album_columns_menu()}
      aria-describedby="album-columns-note"
    >
      <div class="label" aria-hidden="true">{m.album_columns_visible()}</div>
      <DropdownMenu.Group aria-label={m.album_columns_visible()}>
        {#each choices as choice (choice.column)}
          {@const on = shown.includes(choice.column)}
          <DropdownMenu.CheckboxItem
            class="menu-item"
            checked={on}
            closeOnSelect={false}
            onCheckedChange={(checked) =>
              void savePrefs({ tracks_columns: toggleColumn(shown, choice.column, checked) })}
          >
            <span class="box" class:on aria-hidden="true">
              {#if on}<Icon name="check" size={13} />{/if}
            </span>
            {choice.label}
          </DropdownMenu.CheckboxItem>
        {/each}
      </DropdownMenu.Group>
      <DropdownMenu.Separator class="menu-separator" />
      <!-- Read as the description of the menu: text is no entry of a menu. -->
      <div id="album-columns-note" class="note" aria-hidden="true">{m.album_columns_note()}</div>
      <DropdownMenu.Item
        class="menu-item"
        onSelect={() => void savePrefs({ tracks_columns: [...DEFAULT_COLUMNS] })}
      >
        <Icon name="reset" size={18} />{m.album_columns_reset()}
      </DropdownMenu.Item>
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>

<style>
  .label {
    padding: 8px 10px 6px;
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    color: var(--text-subtle);
  }

  .box {
    flex: 0 0 20px;
    height: 20px;
    display: grid;
    place-items: center;
    border: 1.5px solid var(--white-30);
    border-radius: 6px;
    color: var(--on-accent);
  }

  .box.on {
    border-color: var(--accent);
    background: var(--accent);
  }

  .note {
    max-width: 240px;
    padding: 4px 10px 6px;
    font-size: var(--font-size-sm);
    color: var(--text-subtle);
  }
</style>
