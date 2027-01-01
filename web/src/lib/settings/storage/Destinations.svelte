<script lang="ts">
  import Select from '../../components/Select.svelte';
  import { m } from '../../paraglide/messages';
  import type { RootCheck } from './access.svelte';
  import {
    categories,
    categoryLabels,
    categoryHint,
    destinationName,
    savedDestination,
    type Category,
    type Storage
  } from './destinations';
  import type { StorageDraft } from './draft.svelte';
  import { nameOf } from './status';

  let {
    storage,
    draft,
    check,
    legacy
  }: { storage: Storage; draft: StorageDraft; check: RootCheck; legacy: boolean } = $props();
  const id = $props.id();
  const library = $derived(check.library);
  const items = $derived(
    (['data', 'album'] as const).map((value) => ({ value, label: destinationName(library, value) }))
  );

  function select(category: Category, value: string) {
    if (draft.saving || (value !== 'data' && value !== 'album')) return;
    draft.select(
      { library, category, destination: value },
      savedDestination(storage, library, category)
    );
    if (value === 'album') void check.check('select');
  }
</script>

<div class="choices">
  {#each categories(library) as category (category)}
    {@const saved = savedDestination(storage, library, category)}
    {@const value =
      draft.changes.find((item) => item.library === library && item.category === category)
        ?.destination ?? saved}
    {@const label = categoryLabels[category]()}
    {@const note = category.startsWith('artist_') ? ' storage-artist-files' : ''}
    <div class="choice">
      <div>
        <strong>{label}</strong>
        <div id={id + '-' + category}>
          <p>{categoryHint(library, category, value === 'album')}</p>
          {#if category === 'lyrics' && legacy}<p>{m.storage_legacy()}</p>{/if}
          {#if value !== saved}
            <p class="unsaved">
              {m.storage_unsaved_row({ value: destinationName(library, saved) })}
              {#if value === 'data'}
                {m.storage_back_to_db()}{/if}
            </p>
          {/if}
        </div>
      </div>
      <Select
        {items}
        {value}
        hideLabel
        label={label + ' · ' + nameOf(library)}
        describedBy={id + '-' + category + note}
        disabled={draft.saving}
        onchange={(next) => select(category, next)}
      />
    </div>
  {/each}
</div>

<style>
  .choices {
    container-type: inline-size;
  }
  .choice {
    display: flex;
    align-items: center;
    justify-content: space-between;
    box-sizing: border-box;
    min-height: 68px;
    padding-block: 10px;
    gap: 10px 16px;
    border-top: 1px solid var(--white-07);
  }
  .choice :global(.select) {
    flex: none;
    max-width: 100%;
    white-space: normal;
    text-align: left;
  }
  strong {
    font-weight: 600;
  }
  p {
    margin: 2px 0 0;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
  .unsaved {
    color: var(--text-2);
  }
  @container (max-width:399px) {
    .choice {
      flex-direction: column;
      align-items: flex-start;
    }
  }
</style>
