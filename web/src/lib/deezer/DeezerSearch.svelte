<script lang="ts">
  import { api } from '../api';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import Icon from '../components/Icon.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import type { Found, Mode } from './deezer';
  import { failed as refused, importAlbum, importedMessage, restoreAlbum } from './importing';
  import Match from './Match.svelte';
  import type { Choices, Mapped } from './matching';
  import Offline from './Offline.svelte';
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
  let busy = $state(false);
  let picked = $state(0);
  let field = $state<HTMLInputElement>();
  /** 0: "Cerca", 1: "Confronta", 2: "Abbina i brani". */
  let step = $state(0);
  let mode: Mode = $state('replace');
  let useCover = $state(true);
  /** The changes of the user to the matches of step 3, for the Deezer album `matched`. */
  let choices: Choices = $state({});
  let matched = 0;
  /** Whether a file is left to check or without a track. */
  let incomplete = $state(false);
  /** Whether every title matches in step 2: the import needs no step 3. */
  let direct = $state(false);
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

  async function search(words: string) {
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
    } catch {
      if (call !== calls) return;
      results = undefined;
      failed = true;
    } finally {
      if (call === calls) busy = false;
    }
  }

  /** Opening the panel is the user's action that lets melodico ask Deezer. */
  function toggle(next: boolean) {
    if (next && !open) {
      query = '';
      results = undefined;
      step = 0;
      mode = 'replace';
      useCover = true;
      choices = {};
      void search('');
    }
    if (!next) calls++;
    open = next;
  }

  /** Opens the panel, as its button does. */
  export function show() {
    toggle(true);
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void search(query);
  }

  /** Step 4: the import of the Deezer album chosen, as the steps before show it. */
  async function save() {
    const found = results?.[picked];
    if (!found || importing) return;
    // The shared panel of the menus may hold another album by the time "Annulla" is clicked.
    const id = albumId;
    importing = true;
    try {
      const body = { deezer_album_id: found.id, mode, use_cover: useCover, mapping };
      const imported = await importAlbum(id, body);
      toggle(false);
      // "Importato": "Annulla" brings back the values of the files.
      toast(importedMessage(imported), 10000, {
        label: m.deezer_cancel(),
        run: () => void undo(id)
      });
    } catch (e) {
      refused(e);
    } finally {
      importing = false;
    }
  }

  async function undo(id: number) {
    try {
      await restoreAlbum(id);
      toast(m.deezer_undone());
    } catch (e) {
      refused(e);
    }
  }

  /** Whether the results come back from step 2: the result chosen takes the focus again. */
  let back = $state(false);

  /** Step 2; the choices of step 3 for another Deezer album do not hold. */
  function next() {
    const id = results?.[picked]?.id ?? 0;
    if (id !== matched) choices = {};
    matched = id;
    back = true;
    step = 1;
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
  wide
>
  {#snippet subhead()}
    <ol class="steps" aria-label={m.deezer_steps()}>
      {#each steps as label, i (label)}
        <li aria-current={i === step ? 'step' : undefined}><span>{i + 1}</span>{label}</li>
      {/each}
    </ol>
  {/snippet}
  {#if step === 2 && results?.[picked]}
    <Match {albumId} found={results[picked]} bind:choices bind:incomplete bind:mapping />
  {:else if step === 1 && results?.[picked]}
    <Review
      {albumId}
      found={results[picked]}
      {choices}
      bind:mode
      bind:useCover
      bind:direct
      bind:mapping
    />
  {:else}
    <form class="search" onsubmit={submit}>
      <label class="field" data-focus-ring>
        <Icon name="search" size={18} />
        <span class="visually-hidden">{m.deezer_query()}</span>
        <input
          type="search"
          bind:value={query}
          bind:this={field}
          placeholder={m.deezer_query_placeholder()}
          maxlength={200}
        />
      </label>
      <Button type="submit" variant="primary">{m.deezer_search()}</Button>
    </form>
    <div class="state" aria-live="polite" aria-busy={busy}>
      {#if busy}
        <p class="count">{m.deezer_searching()}</p>
      {:else if failed}
        <Offline onretry={() => void search(query)} />
      {:else if results?.length === 0}
        <div class="empty">
          <Icon name="search" size={22} />
          <p class="strong">{m.deezer_empty()}</p>
          <p>{m.deezer_empty_hint()}</p>
        </div>
      {:else if results}
        <p class="count">{m.deezer_results_count({ count: results.length, query: searched })}</p>
      {/if}
    </div>
    {#if !busy && results?.length}
      <Results {results} {files} bind:picked oncontinue={next} focus={back} />
    {/if}
  {/if}
  {#snippet footer()}
    <p class="notice">{m.settings_deezer_notice()}</p>
    {#if step === 2}
      <Button onclick={() => (step = 1)}>{m.deezer_back()}</Button>
      <Button variant="primary" icon="check" disabled={importing} onclick={save}>
        {importLabel}
      </Button>
    {:else if step === 1}
      <Button onclick={() => (step = 0)}>{m.deezer_back()}</Button>
      {#if direct}
        <Button variant="primary" icon="check" disabled={importing} onclick={save}>
          {importLabel}
        </Button>
      {:else}
        <Button variant="primary" onclick={() => (step = 2)}>{m.deezer_to_match()}</Button>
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

  .steps {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin: -8px 0 0;
    padding: 0;
    list-style: none;
  }

  .steps li {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text-subtle);
    font-size: var(--font-size-md);
    font-weight: 600;
  }

  .steps li + li::before {
    content: '';
    width: 22px;
    height: 1px;
    background: var(--white-18);
  }

  .steps span {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    box-sizing: border-box;
    border: 1px solid var(--white-18);
    border-radius: 50%;
    font-size: var(--font-size-xs);
    font-weight: 800;
  }

  .steps [aria-current] {
    color: var(--text);
  }

  .steps [aria-current] span {
    border-color: transparent;
    background: var(--accent);
    color: var(--on-accent);
  }

  .search {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .field {
    flex: 1;
    /* The field narrows on a phone: "Cerca" stays inside the dialog. */
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 48px;
    padding: 0 14px;
    border: 1px solid var(--white-18);
    border-radius: 12px;
    background: var(--surface-field);
    color: var(--text-muted);
  }

  .field:focus-within {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-base);
    outline: none;
  }

  .count {
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  .strong {
    color: var(--text);
    font-size: var(--font-size-base);
    font-weight: 600;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-2);
    padding: 40px 20px;
    border: 1px dashed var(--white-16);
    border-radius: 16px;
    color: var(--text-muted);
    font-size: var(--font-size-md);
    text-align: center;
  }

  .notice {
    flex: 1;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
</style>
