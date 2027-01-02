<script lang="ts">
  import { onMount } from 'svelte';
  import { conflictKind } from './conflict';
  import { api } from '../api';
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import Switch from '../components/Switch.svelte';
  import { m } from '../paraglide/messages';
  import ServiceOffline from '../components/ServiceOffline.svelte';
  import ComparisonTable from './ComparisonTable.svelte';
  import type { Found, Mode, Preview } from './deezer';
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
    onblocked,
    onstale,
    revision = $bindable(''),
    found,
    mode = $bindable('replace'),
    useCover = $bindable(true),
    choices = {},
    direct = $bindable(false),
    ready = $bindable(false),
    mapping = $bindable([])
  }: {
    albumId: number;
    onstale: () => void;
    revision: string;
    onblocked: (kind: string) => void;
    found: Found;
    mode?: Mode;
    useCover?: boolean;
    choices?: Choices;
    direct?: boolean;
    ready?: boolean;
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
    } catch (e) {
      if (!active || call !== calls) return;
      const kind = conflictKind(e);
      if (kind) onblocked(kind);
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
  let active = true;
  let checked = $state(false);
  let matching: Matching | undefined = $state();
  const rows = $derived(matching ? rowsOf(matching, choices) : []);
  const sameTitles = $derived(!!matching && allTitlesMatch(matching, rows));
  $effect(() => {
    direct = sameTitles;
    // A match can arrive while the requested preview is still being checked.
    if (
      preview &&
      ((revision && revision !== preview.revision) ||
        (matching && matching.revision !== preview.revision))
    ) {
      onstale();
      return;
    }
    if (preview) revision = preview.revision;
    ready = checked && !busy && !!revision && preview?.mode === mode;
    mapping = ready ? mappingOf(rows) : [];
  });

  async function loadMatching(deezerId: number) {
    try {
      const { data } = await api.POST('/api/albums/{id}/deezer/match', {
        params: { path: { id: albumId } },
        body: { deezer_album_id: deezerId }
      });
      matching = data;
    } catch (e) {
      const kind = conflictKind(e);
      if (active && kind) onblocked(kind);
      matching = undefined;
    } finally {
      checked = true;
    }
  }

  onMount(() => {
    void loadMatching(found.id);
    // The step replaces the control that had the focus: the mode chosen takes it.
    buttons[modes.findIndex(([value]) => value === mode)]?.focus();
    return () => {
      active = false;
    };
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
      <ServiceOffline
        title={m.deezer_offline()}
        hint={m.deezer_offline_hint()}
        onretry={() => void load(found.id, mode)}
      />
    {:else}
      {#if !busy && sameTitles && preview?.fields.length && preview.fields.every((row) => row.outcome === 'same')}
        <p role="status">{m.deezer_up_to_date()}</p>
      {/if}
      <ComparisonTable
        {preview}
        {busy}
        tracks={matching ? tracksLine(matching, rows) : undefined}
      />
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
</style>
