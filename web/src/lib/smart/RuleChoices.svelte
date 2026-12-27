<script lang="ts">
  import { untrack } from 'svelte';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import TextField from '../components/TextField.svelte';
  import { m } from '../paraglide/messages';
  import { choiceLabel } from './labels';
  import { MAX_IDS, selectedIds, type Choice, type SmartRule } from './rules';

  let {
    rule,
    label,
    title,
    choices,
    onchange
  }: {
    rule: SmartRule;
    label: string;
    title: string;
    choices: Choice[];
    onchange: (rule: SmartRule) => void;
  } = $props();

  let open = $state(false);
  let search = $state('');
  let form = $state<HTMLDivElement>();
  let pinned = $state<number[]>([]);
  let limit = $state(100);
  const ids = $derived(selectedIds(rule));
  const names = $derived(
    new Map(choices.map((c) => [c.id, c.missing ? m.smart_unavailable({ name: c.name }) : c.name]))
  );
  const text = $derived(ids.length ? choiceLabel(ids, names) : m.smart_choose());
  const matches = $derived.by(() => {
    if (!open) return [];
    const term = search.trim().toLocaleLowerCase();
    const first = new Set(pinned);
    const top = pinned.map((id) => ({ id, name: names.get(id) ?? m.smart_missing_id({ id }) }));
    return [...top, ...choices.filter((c) => !c.missing && !first.has(c.id))].filter((c) =>
      c.name.toLocaleLowerCase().includes(term)
    );
  });

  // Keep the order stable while toggling. When reopened, show the selected values first.
  $effect(() => {
    if (open) {
      pinned = untrack(() => [...ids]);
      search = '';
      limit = 100;
    }
  });

  function toggle(id: number) {
    const next = ids.includes(id) ? ids.filter((n) => n !== id) : [...ids, id];
    if (next.length <= MAX_IDS) onchange({ ...rule, value: next.length === 1 ? next[0] : next });
  }
</script>

<Dialog
  bind:open
  {title}
  closeLabel={m.close()}
  initialFocus={() => form?.querySelector('input') ?? undefined}
>
  {#snippet trigger(props)}
    <button {...props} type="button" class="btn btn-secondary choose" aria-label="{label} · {text}">
      {text}
    </button>
  {/snippet}
  <div class="choices" bind:this={form}>
    <TextField
      type="search"
      label={m.smart_choice_search()}
      bind:value={search}
      autocomplete="off"
      oninput={() => (limit = 100)}
    />
    <p role="status">
      {ids.length
        ? m.smart_choice_count({ count: ids.length, max: MAX_IDS })
        : m.smart_choose_to_save()}
    </p>
    {#if matches.length}
      <ul aria-label={title}>
        {#each matches.slice(0, limit) as item (item.id)}
          {@const checked = ids.includes(item.id)}
          <li>
            <label>
              <input
                type="checkbox"
                {checked}
                disabled={!checked && ids.length >= MAX_IDS}
                onchange={() => toggle(item.id)}
              />
              <span>{item.name}</span>
            </label>
          </li>
        {/each}
      </ul>
      {#if matches.length > limit}
        <Button onclick={() => (limit += 100)}>{m.smart_choice_more()}</Button>
      {/if}
    {:else}
      <p role="status">{m.search_empty()}</p>
    {/if}
  </div>
  {#snippet footer()}
    <Button variant="primary" onclick={() => (open = false)}>{m.key_done()}</Button>
  {/snippet}
</Dialog>

<style>
  .choose {
    min-width: 0;
    max-width: 100%;
    height: auto;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .choices :global(input[type='search']) {
    min-width: 0;
    width: 100%;
  }

  .choices {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  p {
    margin: 0;
    color: var(--text-2);
  }

  ul {
    max-height: min(45vh, 420px);
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  label {
    display: flex;
    align-items: center;
    min-height: 44px;
    padding: 0 var(--space-2);
    gap: var(--space-3);
    border-radius: var(--radius-md);
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  label:hover,
  label:focus-within {
    background: var(--white-05);
  }

  input {
    flex: none;
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }
</style>
