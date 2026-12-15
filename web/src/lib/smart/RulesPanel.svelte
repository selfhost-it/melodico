<script lang="ts">
  import { DropdownMenu, Switch } from 'bits-ui';
  import { tick } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import MenuItems from '../components/MenuItems.svelte';
  import type { MenuItem } from '../components/menu';
  import Select from '../components/Select.svelte';
  import { m } from '../paraglide/messages';
  import type { Editor } from './editor.svelte';
  import { FIELD_LABEL, orderLabel } from './labels';
  import { FIELDS, LIMITS, newRule, ORDERS, type SmartMatch, type SmartOrder } from './rules';
  import RuleRow from './RuleRow.svelte';
  import Segmented from './Segmented.svelte';

  type Named = { id: number; name: string };

  /**
   * The rules of the editor: "tutte le regole" or "almeno una", a row for each
   * rule with the tracks that meet it, "Aggiungi regola", "Ordina per" and "Solo i primi".
   */
  let {
    editor,
    hits,
    genres,
    artists
  }: { editor: Editor; hits: Map<number, number>; genres: Named[]; artists: Named[] } = $props();

  const matches: { key: SmartMatch; label: string }[] = $derived([
    { key: 'all', label: m.smart_match_all() },
    { key: 'any', label: m.smart_match_any() }
  ]);
  const conj = (i: number) =>
    i === 0
      ? m.smart_conj_first()
      : editor.match === 'all'
        ? m.smart_conj_all()
        : m.smart_conj_any();
  const firstOf = (list: Named[]) => list[0]?.id;
  let list: HTMLElement | undefined = $state();
  let added = false;

  // A new rule takes the focus, on its field, instead of "Aggiungi regola": once the menu is gone,
  // because WebKit moves the focus again when the menu unmounts.
  async function focusAdded(open: boolean) {
    if (open || !added) return;
    added = false;
    await tick();
    list?.querySelector<HTMLElement>('li:last-child button')?.focus();
  }
  const additions: MenuItem[] = $derived(
    FIELDS.map((f) => ({
      label: FIELD_LABEL[f](),
      onSelect: () => {
        added = true;
        editor.add(
          newRule(
            f,
            f === 'genre' ? firstOf(genres) : f === 'artist' ? firstOf(artists) : undefined
          )
        );
      }
    }))
  );
  const orders = $derived(ORDERS.map((o) => ({ value: o, label: orderLabel(o) })));
  const limits = $derived(
    [...new Set([...LIMITS, editor.limit])]
      .sort((a, b) => a - b)
      .map((n) => ({ value: String(n), label: String(n) }))
  );
</script>

<section class="rules" aria-labelledby="smart-rules">
  <div class="top">
    <h2 id="smart-rules">{m.smart_rules()}</h2>
    <div class="match">
      {m.smart_match_lead()}
      <Segmented
        label={m.smart_match()}
        options={matches}
        value={editor.match}
        onpick={(match) => editor.setMatch(match)}
      />
    </div>
  </div>
  {#if editor.rows.length}
    <ol bind:this={list}>
      {#each editor.rows as row, i (row.key)}
        <RuleRow
          rule={row.rule}
          n={i + 1}
          conj={conj(i)}
          hits={hits.get(row.key)}
          {genres}
          {artists}
          onchange={(rule) => editor.update(row.key, rule)}
          onremove={() => editor.remove(row.key)}
        />
      {/each}
    </ol>
  {:else}
    <p class="none">{m.smart_no_rules()}</p>
  {/if}
  <DropdownMenu.Root onOpenChangeComplete={(open) => void focusAdded(open)}>
    <DropdownMenu.Trigger class="btn btn-secondary add">
      <Icon name="plus" size={18} />{m.smart_add_rule()}
    </DropdownMenu.Trigger>
    <DropdownMenu.Portal>
      <DropdownMenu.Content
        class="menu"
        sideOffset={8}
        align="start"
        onCloseAutoFocus={(e) => {
          if (added) e.preventDefault();
        }}
      >
        <MenuItems items={additions} />
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  </DropdownMenu.Root>
  <div class="order" title={m.smart_order_hint()}>
    <Select
      items={orders}
      value={editor.order}
      label={m.smart_order()}
      onchange={(o) => (editor.order = o as SmartOrder)}
    />
    <span class="limit">
      <Switch.Root class="switch" bind:checked={editor.limitOn} aria-label={m.smart_limit()}>
        <Switch.Thumb class="switch-thumb" />
      </Switch.Root>
      <span>{m.smart_limit_first()}</span>
      <Select
        items={limits}
        value={String(editor.limit)}
        label={m.smart_limit_count()}
        hideLabel
        onchange={(n) => (editor.limit = Number(n))}
      />
    </span>
  </div>
</section>

<style>
  .rules {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-4);
    min-width: 0;
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    align-self: stretch;
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-h4);
  }

  .match {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
    color: var(--text-3);
  }

  ol {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    align-self: stretch;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .none {
    margin: 0;
    color: var(--text-muted);
  }

  .order {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-4);
    align-self: stretch;
    padding-top: var(--space-4);
    border-top: 1px solid var(--white-08);
  }

  .limit {
    display: inline-flex;
    align-items: center;
    gap: var(--space-3);
  }
</style>
