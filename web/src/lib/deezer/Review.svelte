<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../api';
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import Switch from '../components/Switch.svelte';
  import { m } from '../paraglide/messages';
  import Offline from './Offline.svelte';
  import { fieldLabel, outcomeLabel, valueOf, type Found, type Mode, type Preview } from './deezer';
  import {
    allTitlesMatch,
    mappingOf,
    rowsOf,
    tracksLine,
    type Choices,
    type Mapped,
    type Matching
  } from './matching';

  /**
   * Step 2 of "Metadati da Deezer", "Confronta": the cover and the data of the
   * album `albumId` against those of the Deezer album `found`, with the result of the mode chosen for
   * each field. The server works the table out again when the mode changes; it asks Deezer nothing then.
   * The row "Brani" gives the result of the matches of step 3 with the `choices` of the user; `direct`
   * tells whether every title matches, so the import needs no step 3; `mapping` is what it imports then.
   */
  let {
    albumId,
    found,
    mode = $bindable('replace'),
    useCover = $bindable(true),
    choices = {},
    direct = $bindable(false),
    mapping = $bindable([])
  }: {
    albumId: number;
    found: Found;
    mode?: Mode;
    useCover?: boolean;
    choices?: Choices;
    direct?: boolean;
    mapping?: Mapped[];
  } = $props();

  const id = $props.id();
  const modes: [Mode, () => string][] = [
    ['replace', m.deezer_mode_replace],
    ['fill', m.deezer_mode_fill]
  ];
  const buttons: HTMLButtonElement[] = $state([]);

  let preview: Preview | undefined = $state();
  let failed = $state(false);
  let busy = $state(false);
  /** The last preview asked for: the answer of an older one is too late. */
  let calls = 0;

  async function load(deezerId: number, asked: Mode) {
    const call = ++calls;
    busy = true;
    failed = false;
    try {
      const { data } = await api.POST('/api/albums/{id}/deezer/preview', {
        params: { path: { id: albumId } },
        body: { deezer_album_id: deezerId, mode: asked }
      });
      if (call !== calls || !data) return;
      preview = data;
    } catch {
      if (call !== calls) return;
      preview = undefined;
      failed = true;
    } finally {
      if (call === calls) busy = false;
    }
  }

  $effect(() => {
    void load(found.id, mode);
  });

  /** The matches of step 3; without them, the row "Brani" compares the numbers of tracks. */
  let matching: Matching | undefined = $state();
  const rows = $derived(matching ? rowsOf(matching, choices) : []);
  $effect(() => {
    direct = !!matching && allTitlesMatch(matching, rows);
    mapping = mappingOf(rows);
  });

  async function loadMatching(deezerId: number) {
    try {
      const { data } = await api.POST('/api/albums/{id}/deezer/match', {
        params: { path: { id: albumId } },
        body: { deezer_album_id: deezerId }
      });
      matching = data;
    } catch {
      matching = undefined;
    }
  }

  onMount(() => {
    void loadMatching(found.id);
    // The step replaces the control that had the focus: the mode chosen takes it.
    buttons[modes.findIndex(([value]) => value === mode)]?.focus();
  });
</script>

<div class="review">
  <section class="covers" aria-labelledby="{id}-cover">
    <h3 id="{id}-cover" class="label">{m.deezer_cover()}</h3>
    <div class="pair">
      <figure>
        <span class="small">
          <Cover
            src={preview?.file_cover ? `/api/images/album/${albumId}?size=256` : undefined}
            seed={`${albumId}`}
          />
        </span>
        <figcaption>
          {#if preview?.file_cover}
            {m.deezer_cover_files(preview.file_cover)}
          {:else if preview}
            {m.deezer_cover_none()}
          {/if}
        </figcaption>
      </figure>
      {#if preview?.deezer_cover}
        <Icon name="chevron-right" size={18} />
        <figure>
          <span class="large">
            <Cover src="/api/deezer/albums/{found.id}/cover?size=256" seed={found.title} />
          </span>
          <figcaption class="deezer">{m.deezer_cover_deezer(preview.deezer_cover)}</figcaption>
        </figure>
      {/if}
    </div>
    {#if preview?.deezer_cover}
      <Switch bind:checked={useCover} label={m.deezer_cover_use()} />
    {/if}
  </section>
  <section class="data" aria-labelledby="{id}-data">
    <div class="head">
      <h3 id="{id}-data" class="label">{m.deezer_data()}</h3>
      <div class="modes" role="group" aria-label={m.deezer_modes()}>
        {#each modes as [value, label], i (value)}
          <button
            type="button"
            aria-pressed={mode === value}
            bind:this={buttons[i]}
            onclick={() => (mode = value)}
          >
            {label()}
          </button>
        {/each}
      </div>
    </div>
    <p class="hint">
      {mode === 'fill' ? m.deezer_mode_fill_hint() : m.deezer_mode_replace_hint()}
    </p>
    {#if failed}
      <Offline onretry={() => void load(found.id, mode)} />
    {:else}
      <table aria-busy={busy}>
        <caption class="visually-hidden">{m.deezer_compare()}</caption>
        <thead>
          <tr>
            <th scope="col">{m.deezer_col_field()}</th>
            <th scope="col">{m.deezer_col_file()}</th>
            <th scope="col">{m.deezer_col_deezer()}</th>
            <th scope="col">{m.deezer_col_result()}</th>
          </tr>
        </thead>
        <tbody>
          {#each preview?.fields ?? [] as row (row.field)}
            {@const file = valueOf(row.field, row.file)}
            {@const deezer = valueOf(row.field, row.deezer)}
            <tr>
              <th scope="row">{fieldLabel(row.field)}</th>
              {#if row.field === 'track_count' && matching}
                <td colspan="3" class="line">{tracksLine(matching, rows)}</td>
              {:else}
                <td class={{ empty: !file }}>{file ?? m.deezer_value_empty()}</td>
                <td class={['deezer', { empty: !deezer }]}>{deezer ?? m.deezer_value_empty()}</td>
                <td><span class={['outcome', row.outcome]}>{outcomeLabel(row.outcome)}</span></td>
              {/if}
            </tr>
          {:else}
            <tr><td colspan="4" class="empty">{m.deezer_comparing()}</td></tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </section>
</div>

<style>
  p,
  h3,
  figure {
    margin: 0;
  }

  .review {
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    gap: 24px;
    align-items: start;
  }

  @media (max-width: 760px) {
    .review {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  section {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .label {
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  .pair {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--icon-off);
  }

  figure {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }

  .small {
    width: 96px;
    --radius-xl: 10px;
  }

  .large {
    width: 120px;
    --radius-xl: 12px;
  }

  .small,
  .large {
    --shadow-card: none;
  }

  figcaption {
    max-width: 120px;
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    text-align: center;
  }

  figcaption.deezer {
    color: var(--text-2);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .modes {
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--white-14);
    border-radius: 999px;
  }

  .modes button {
    height: 32px;
    padding: 0 12px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--text-2);
    font: inherit;
    font-size: var(--font-size-sm);
    font-weight: 600;
    cursor: pointer;
  }

  .modes button[aria-pressed='true'] {
    background: var(--text);
    color: var(--bg);
  }

  .hint {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  table {
    width: 100%;
    border: 1px solid var(--white-08);
    border-radius: 14px;
    border-spacing: 0;
    table-layout: fixed;
    font-size: var(--font-size-md);
  }

  th,
  td {
    height: 44px;
    padding: 0 6px;
    overflow: hidden;
    text-align: left;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  th:first-child,
  td:first-child {
    width: 120px;
    padding-left: 14px;
  }

  th:last-child,
  td:last-child {
    width: 120px;
    padding-right: 14px;
  }

  thead th {
    height: 38px;
    background: var(--white-04);
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  tbody th {
    color: var(--text-muted);
    font-weight: 400;
  }

  tbody tr > * {
    border-top: 1px solid var(--white-06);
  }

  td {
    color: var(--text-2);
  }

  td.deezer {
    color: var(--text);
    font-weight: 600;
  }

  td.line {
    white-space: normal;
  }

  td.empty {
    color: var(--text-subtle);
    font-weight: 400;
  }

  .outcome {
    padding: 2px 9px;
    border-radius: 999px;
    background: var(--white-06);
    color: var(--text-2);
    font-size: var(--font-size-xs);
    font-weight: 700;
  }

  .outcome.same {
    color: var(--text-muted);
  }

  .outcome.replaced,
  .outcome.added {
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
