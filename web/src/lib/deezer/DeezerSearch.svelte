<script lang="ts">
  import { conflictKind } from './conflict';
  import MetadataConflict from './MetadataConflict.svelte';
  import { api, ApiError } from '../api';
  import Button from '../components/Button.svelte';
  import DialogSteps from '../components/DialogSteps.svelte';
  import Dialog from '../components/Dialog.svelte';
  import MetadataSearch from '../components/MetadataSearch.svelte';
  import MetadataStatus from '../components/MetadataStatus.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import type { Found, Mode } from './deezer';
  import { failed as refused, importAlbum, importedMessage, restoreAlbum } from './importing';
  import Match from './Match.svelte';
  import type { Choices, Mapped } from './matching';
  import ServiceOffline from '../components/ServiceOffline.svelte';
  import Results from './Results.svelte';
  import Review from './Review.svelte';

  /**
   * "Cerca metadati" and its panel "Metadati da Deezer". Step 1:
   * opening it searches Deezer for the album `albumId` with the default words of the server;
   * Enter in the field searches again. "Continua" goes to step 2, "Confronta",
   * then step 3, "Abbina i brani", unless every title matches; "Indietro" goes
   * back a step. The import closes the panel and tells what it did. Without `button`, `show()`
   * opens it (the menu of an album: lib/deezer/panel.ts).
   */
  let { albumId, button = true }: { albumId: number; button?: boolean } = $props();

  let open = $state(false);
  let query = $state('');
  let searched = $state('');
  let results: Found[] | undefined = $state();
  /** The tracks of the album of the library. */
  let files = $state(0);
  let failed = $state(false);
  let blocked = $state<string>();
  let resumeEdition = $state<number>();
  let busy = $state(false);
  let picked = $state(0);
  let field = $state<HTMLInputElement>();
  /** 0: "Cerca", 1: "Confronta", 2: "Abbina i brani". */
  let step = $state(0);
  const edition = $derived(step > 0 ? results?.[picked]?.id : resumeEdition);
  let mode: Mode = $state('replace');
  let useCover = $state(true);
  /** The changes of the user to the matches of step 3, for the Deezer album `matched`. */
  let choices: Choices = $state({});
  let matched = 0;
  /** Whether a file is left to check or without a track. */
  let incomplete = $state(false);
  /** Whether every title matches in step 2: the import needs no step 3. */
  let direct = $state(false);
  let revision = $state('');
  let stale = $state(false);
  let ready = $state(false);
  /** The Deezer track of each file, as step 2 or 3 shows them. */
  let mapping: Mapped[] = $state([]);
  let importing = $state(false);
  /** The last search: the answer of an older one is too late. */
  let calls = 0;

  const steps = [m.deezer_step_search(), m.deezer_step_review(), m.deezer_step_match()];
  const importLabel = $derived(
    step === 2 && incomplete
      ? m.deezer_import_anyway()
      : useCover && results?.[picked]?.has_cover
        ? m.deezer_import_cover()
        : m.deezer_import()
  );

  async function search(words: string, requested?: number) {
    const call = ++calls;
    /** What the field holds now: words typed while the search runs stay. */
    const typed = query;
    back = false;
    busy = true;
    failed = false;
    try {
      const { data } = await api.POST('/api/albums/{id}/deezer/search', {
        params: { path: { id: albumId } },
        body: { q: words }
      });
      if (call !== calls || !data) return;
      if (query === typed) query = data.query;
      searched = data.query;
      results = data.results;
      files = data.tracks;
      picked = 0;
      if (requested) {
        const index = results.findIndex((a) => a.id === requested);
        if (index >= 0) {
          picked = index;
          next();
        }
      }
    } catch (e) {
      if (call !== calls) return;
      blocked = conflictKind(e);
      results = undefined;
      failed = !blocked;
    } finally {
      if (call === calls) busy = false;
    }
  }

  /** Opening the panel is the user's action that lets melodico ask Deezer. */
  function toggle(next: boolean, requested?: number) {
    if (next && !open) {
      query = '';
      results = undefined;
      step = 0;
      mode = 'replace';
      useCover = true;
      choices = {};
      blocked = undefined;
      stale = false;
      revision = '';
      resumeEdition = requested;
      mapping = [];
      direct = false;
      void search(requested ? String(requested) : '', requested);
    }
    if (!next) calls++;
    open = next;
  }

  /** Opens the panel, as its button does. */
  export function show(requested?: number) {
    toggle(true, requested);
  }

  /** Step 4: the import of the Deezer album chosen, as the steps before show it. */
  async function save() {
    const found = results?.[picked];
    if (!found || importing || blocked || stale || !revision || !mapping.length) return;
    const call = calls;
    // The shared panel of the menus may hold another album by the time "Annulla" is clicked.
    const id = albumId;
    importing = true;
    try {
      const body = { revision, deezer_album_id: found.id, mode, use_cover: useCover, mapping };
      const imported = await importAlbum(id, body);
      if (call === calls) toggle(false);
      // "Importato": "Annulla" brings back the values of the files.
      toast(importedMessage(imported), 10000, {
        label: m.deezer_cancel(),
        run: () => void undo(id)
      });
    } catch (e) {
      const kind = conflictKind(e);
      if (kind && call === calls) blocked = kind;
      else if (
        call === calls &&
        e instanceof ApiError &&
        e.status === 409 &&
        e.code === 'comparison_changed'
      )
        expired();
      else refused(e, { album: id, edition: found.id, restore: false });
    } finally {
      importing = false;
    }
  }

  async function undo(id: number) {
    try {
      await restoreAlbum(id);
      toast(m.deezer_undone());
    } catch (e) {
      refused(e, { album: id, restore: true });
    }
  }

  /** Whether the results come back from step 2: the result chosen takes the focus again. */
  let back = $state(false);

  /** Step 2; the choices of step 3 for another Deezer album do not hold. */
  function next() {
    const id = results?.[picked]?.id ?? 0;
    if (id !== matched || stale) {
      choices = {};
      revision = '';
    }
    stale = false;
    mapping = [];
    matched = id;
    back = true;
    ready = false;
    step = 1;
  }

  function expired() {
    stale = true;
    mapping = [];
    choices = {};
  }
</script>

{#snippet opener(props: Record<string, unknown>)}
  <Button {...props} icon="search">{m.deezer_search_open()}</Button>
{/snippet}

<Dialog
  bind:open={() => open, toggle}
  title={m.deezer_title()}
  closeLabel={m.close()}
  initialFocus={() => field}
  trigger={button ? opener : undefined}
  wide={!blocked && !stale}
>
  {#snippet subhead()}
    {#if !blocked && !stale}<DialogSteps label={m.deezer_steps()} {steps} current={step} />{/if}
  {/snippet}
  {#if blocked}
    <MetadataConflict
      kind={blocked}
      resume={{ album: albumId, edition, restore: false }}
      close={() => toggle(false)}
    />
  {:else if stale}
    <p role="alert">{m.deezer_sync_expired()}</p>
  {:else if step === 2 && results?.[picked]}
    <Match
      {revision}
      onstale={expired}
      {albumId}
      onblocked={(kind) => (blocked = kind)}
      found={results[picked]}
      bind:choices
      bind:incomplete
      bind:mapping
    />
  {:else if step === 1 && results?.[picked]}
    <Review
      bind:revision
      onstale={expired}
      onblocked={(kind) => (blocked = kind)}
      {albumId}
      found={results[picked]}
      {choices}
      bind:mode
      bind:useCover
      bind:ready
      bind:direct
      bind:mapping
    />
  {:else}
    <MetadataSearch
      bind:field
      bind:query
      label={m.deezer_query()}
      placeholder={m.deezer_query_placeholder()}
      submit={m.deezer_search()}
      onsearch={search}
    />
    <div class="state" aria-live="polite" aria-busy={busy}>
      {#if busy}
        <MetadataStatus message={m.deezer_searching()} />
      {:else if failed}
        <ServiceOffline
          title={m.deezer_offline()}
          hint={m.deezer_offline_hint()}
          onretry={() => void search(query)}
        />
      {:else if results?.length === 0}
        <MetadataStatus message={m.deezer_empty()} hint={m.deezer_empty_hint()} />
      {:else if results}
        <MetadataStatus
          message={m.deezer_results_count({ count: results.length, query: searched })}
        />
      {/if}
    </div>
    {#if !busy && results?.length}
      <Results {results} {files} bind:picked oncontinue={next} focus={back} />
    {/if}
  {/if}
  {#snippet footer()}
    <p class="notice">{m.settings_deezer_notice()}</p>
    {#if blocked}
      <Button onclick={() => toggle(false)}>{m.close()}</Button>
    {:else if stale}
      <Button variant="primary" onclick={next}>{m.recordings_reload()}</Button>
    {:else if step === 2}
      <Button onclick={next}>{m.deezer_back()}</Button>
      <Button variant="primary" icon="check" disabled={importing || !mapping.length} onclick={save}>
        {importLabel}
      </Button>
    {:else if step === 1}
      <Button onclick={() => (step = 0)}>{m.deezer_back()}</Button>
      {#if direct}
        <Button
          variant="primary"
          icon="check"
          disabled={!ready || importing || !mapping.length}
          onclick={save}
        >
          {importLabel}
        </Button>
      {:else}
        <Button
          variant="primary"
          disabled={!ready}
          onclick={() => {
            mapping = [];
            step = 2;
          }}
        >
          {m.deezer_to_match()}
        </Button>
      {/if}
    {:else}
      <Button onclick={() => toggle(false)}>{m.deezer_cancel()}</Button>
      {#if !busy && results?.length}
        <Button variant="primary" onclick={next}>{m.deezer_continue()}</Button>
      {/if}
    {/if}
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0;
  }

  .notice {
    flex: 1;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
</style>
