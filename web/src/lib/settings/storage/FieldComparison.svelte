<script lang="ts">
  import { m } from '../../paraglide/messages';
  import { fieldName, fieldValue, type Choice, type Comparison, type Selection } from './decision';

  let {
    comparison,
    selected = $bindable(),
    busy
  }: {
    comparison: Comparison;
    selected: Selection;
    busy: boolean;
  } = $props();

  function all(choice: Choice) {
    selected = Object.fromEntries(comparison.differences.map((row) => [row.pointer, choice]));
  }
  const sources = ['database', 'file'] as const;
  const source = (choice: Choice) =>
    choice === 'database' ? m.settings_lyrics_data() : 'melodico.json';
</script>

{#if comparison.destination === 'data'}<p class="note">{m.resolve_db_only()}</p>{/if}
<div class="modes">
  <button type="button" disabled={busy} onclick={() => all('database')}>
    {m.resolve_all_db()}
  </button>
  <button type="button" disabled={busy} onclick={() => all('file')}>{m.resolve_all_file()}</button>
</div>
<div class="fields">
  <div class="head" aria-hidden="true">
    <span>{m.deezer_col_field()}</span><span>{source('database')}</span><span>
      {source('file')}
    </span>
  </div>
  {#each comparison.differences as row (row.pointer)}
    {@const field = fieldName(row.pointer)}
    <div role="radiogroup" aria-label={field}>
      <span>{field}</span>
      {#each sources as choice (choice)}
        {@const value = fieldValue(row, choice)}
        <label class:checked={selected[row.pointer] === choice}>
          <input
            type="radio"
            name={row.pointer}
            {value}
            checked={selected[row.pointer] === choice}
            disabled={busy}
            aria-label={[field, source(choice), value].join(' · ')}
            onchange={() => (selected[row.pointer] = choice)}
          />
          <span><small>{source(choice)}</small><bdi>{value}</bdi></span>
        </label>
      {/each}
    </div>
  {/each}
</div>
<p>{m.resolve_hint()}</p>

<style>
  p {
    margin: 0;
    font-size: var(--font-size-sm);
    color: var(--text-muted);
  }
  .note {
    padding: 12px 14px;
    background: var(--white-04);
    border-radius: 14px;
    color: var(--text-2);
  }
  .modes {
    display: flex;
    align-self: start;
    border-radius: 22px;
    border: 1px solid var(--white-12);
  }
  button {
    min-height: 38px;
    flex: auto;
    padding: 6px 14px;
    border: none;
    border-radius: inherit;
    background: none;
    cursor: pointer;
    font: inherit;
    font-weight: 600;
    font-size: var(--font-size-sm);
    color: var(--text-2);
  }
  button:hover {
    background: var(--white-06);
  }
  .fields {
    border-radius: 14px;
    border: 1px solid var(--white-08);
    overflow: hidden;
    font-size: var(--font-size-md);
  }
  .fields > div {
    display: grid;
    grid-template-columns: 22% 39% 39%;
    color: var(--text-muted);
    align-items: center;
    padding: 6px 0;
    overflow-wrap: anywhere;
  }
  .fields > .head {
    background: var(--white-04);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    padding: 12px 0;
    color: var(--text-subtle);
  }
  .head span:not(:last-child) {
    text-transform: uppercase;
  }
  [role='radiogroup'] {
    border-top: 1px solid var(--white-06);
  }
  .fields > div > span,
  label {
    padding: 0 14px;
  }
  label {
    display: flex;
    gap: 10px;
    align-items: center;
    min-height: 44px;
    cursor: pointer;
  }
  label.checked {
    font-weight: 600;
    color: var(--text);
  }
  input {
    margin: 0;
    width: 18px;
    height: 18px;
    flex: none;
    accent-color: var(--accent);
  }
  small {
    display: none;
    color: var(--text-muted);
    font-weight: 400;
  }
  @media (max-width: 640px) {
    .fields > .head {
      display: none;
    }
    .fields > div {
      display: flex;
      flex-direction: column;
      align-items: stretch;
      gap: 6px;
      padding: 12px 0;
    }
    .fields > div > span {
      font-weight: 600;
      color: var(--text);
    }
    small {
      display: block;
    }
    .modes {
      border-radius: 14px;
    }
  }
</style>
